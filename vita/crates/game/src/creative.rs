//! The screen of creative mode: all there is by its tabs, the saved bars, the search, and the player's own things with a
//! place that swallows what one puts there (`CreativeModeInventoryScreen`, `CreativeModeTabs`, `HotbarManager`).
use crate::bag::{self, DARK, Room, sprite};
use crate::hud::{GREY, WHITE, called, item, width};
use crate::platform::Pad;
use crate::render::{HEIGHT, Renderer, WIDTH};
use crate::windows::{At, Way, toward};
use horizon_vita_core::art;
use horizon_vita_core::blocks::Blocks;
use horizon_vita_core::extra;
use horizon_vita_core::items::{self, ARMOR, BAR, SLOTS, Stack, most};
use horizon_vita_core::pack::pack;
use horizon_vita_core::sim::Sim;
use horizon_vita_core::window::{Kind, Press, Slot, Window};

/// The bars one has put by, each as its nine places; nothing for one that was never saved.
pub type Bars = Vec<Option<[Stack; BAR]>>;

/// What a tab has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    /// Its place in the pack's list.
    Things(usize),
    Saved,
    Search,
    Own,
}
struct Tab {
    name: &'static str,
    icon: &'static str,
    /// Above the window or under it, and which from the left.
    top: bool,
    column: usize,
    page: Page,
}
const fn tab(name: &'static str, icon: &'static str, top: bool, column: usize, page: Page) -> Tab {
    Tab { name, icon, top, column, page }
}
/// In the order L and R go through them.
const TABS: [Tab; 13] = [
    tab("Building Blocks", "bricks", true, 0, Page::Things(0)),
    tab("Colored Blocks", "cyan_wool", true, 1, Page::Things(1)),
    tab("Natural Blocks", "grass_block", true, 2, Page::Things(2)),
    tab("Functional Blocks", "oak_sign", true, 3, Page::Things(3)),
    tab("Redstone Blocks", "redstone", true, 4, Page::Things(4)),
    tab("Saved Hotbars", "bookshelf", true, 5, Page::Saved),
    tab("Search Items", "compass", true, 6, Page::Search),
    tab("Tools & Utilities", "diamond_pickaxe", false, 0, Page::Things(6)),
    tab("Combat", "netherite_sword", false, 1, Page::Things(7)),
    tab("Food & Drinks", "golden_apple", false, 2, Page::Things(8)),
    tab("Ingredients", "iron_ingot", false, 3, Page::Things(9)),
    tab("Spawn Eggs", "creeper_spawn_egg", false, 4, Page::Things(10)),
    tab("Survival Inventory", "chest", false, 6, Page::Own),
];
/// Where the pack has everything there is.
const ALL: usize = 5;
const OWN: usize = 12;
const SEARCH: usize = 6;
/// Pixels to one of the game's, the window's size and its corner.
const PX: f32 = 2.0;
const SIZE: [f32; 2] = [195.0, 136.0];
const LEFT: f32 = 142.0;
const TOP: f32 = 68.0;
const ROWS: usize = 5;

/// What the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    /// A place of the list, counted from its first row in sight.
    Cell(usize),
    Slot(Slot),
    Bin,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Creative {
    tab: usize,
    at: Place,
    /// The first row in sight.
    row: usize,
    list: Vec<Stack>,
    way: Way,
    /// The bag's own window: what one carries, and how things go from place to place.
    own: Window,
    word: String,
    /// A word is to be asked for.
    pub asks: bool,
    /// The saved bars were changed.
    pub kept: bool,
    touch: Option<[f32; 2]>,
}
impl Creative {
    pub fn new(blocks: &Blocks, bars: &Bars, own: bool) -> Self {
        let mut new = Self { tab: 0, at: Place::Cell(0), row: 0, list: Vec::new(), way: Way::default(), own: Window::new(Kind::Bag), word: String::new(), asks: false, kept: false, touch: None };
        new.turn(blocks, bars, if own { OWN } else { 0 });
        new
    }
    fn page(&self) -> Page {
        TABS[self.tab].page
    }
    fn turn(&mut self, blocks: &Blocks, bars: &Bars, to: usize) {
        (self.tab, self.row, self.at) = (to, 0, Place::Cell(0));
        self.word.clear();
        self.fill(blocks, bars);
    }
    fn fill(&mut self, blocks: &Blocks, bars: &Bars) {
        let one = |n: &String| {
            let (name, more) = n.split_once('|').unwrap_or((n, ""));
            Some(Stack { more: extra::parse(blocks, more), ..Stack::new(items::by_name(blocks, name)?, 1) })
        };
        let tab = |i: usize| pack().and_then(|p| p.tabs.get(i)).into_iter().flat_map(|t| t.2.iter().filter_map(one));
        self.list = match self.page() {
            Page::Things(i) => tab(i).collect(),
            Page::Search => {
                let word = self.word.to_lowercase();
                tab(ALL).filter(|s| word.is_empty() || called(blocks, s).to_lowercase().contains(&word) || s.name().contains(&word)).collect()
            }
            Page::Saved => {
                let paper = items::by_name(blocks, "paper").unwrap_or(0);
                (0..BAR).flat_map(|i| bars.get(i).copied().flatten().unwrap_or_else(|| std::array::from_fn(|k| if k == i { Stack::new(paper, 1) } else { Stack::default() }))).collect()
            }
            Page::Own => {
                self.at = Place::Slot(Slot::Bag(0));
                Vec::new()
            }
        };
        self.row = self.row.min(self.last_row());
    }
    pub fn search(&mut self, blocks: &Blocks, bars: &Bars, word: &str) {
        if self.page() != Page::Search {
            self.turn(blocks, bars, SEARCH);
        }
        (self.word, self.row, self.at) = (word.trim().into(), 0, Place::Cell(0));
        self.fill(blocks, bars);
    }
    pub fn word(&self) -> &str {
        &self.word
    }
    fn last_row(&self) -> usize {
        self.list.len().div_ceil(BAR).saturating_sub(ROWS)
    }
    /// All the places there are now, each with its corner on the window.
    fn places(&self) -> Vec<(Place, [f32; 2])> {
        let cell = |i: usize, x: f32, y: f32| [x + (i % BAR) as f32 * 18.0, y + (i / BAR) as f32 * 18.0];
        let mut out: Vec<(Place, [f32; 2])> = Vec::new();
        if self.page() == Page::Own {
            out.extend((0..ARMOR).map(|i| (Place::Slot(Slot::Armor(i)), [54.0 + (i / 2) as f32 * 54.0, 6.0 + (i % 2) as f32 * 27.0])));
            out.push((Place::Slot(Slot::Other), [35.0, 20.0]));
            out.extend((BAR..SLOTS).map(|i| (Place::Slot(Slot::Bag(i)), cell(i - BAR, 9.0, 54.0))));
            out.push((Place::Bin, [173.0, 112.0]));
        } else {
            out.extend((0..ROWS * BAR).map(|i| (Place::Cell(i), cell(i, 9.0, 18.0))));
        }
        out.extend((0..BAR).map(|i| (Place::Slot(Slot::Bag(i)), cell(i, 9.0, 112.0))));
        out
    }
    /// What a place of the list has.
    fn cell(&self, i: usize) -> Stack {
        self.list.get(self.row * BAR + i).copied().unwrap_or_default()
    }
    fn corner(t: &Tab) -> [f32; 2] {
        // The last two stand at the right edge.
        let x = if t.column >= 5 { SIZE[0] - 53.0 + (t.column - 5) as f32 * 27.0 } else { t.column as f32 * 27.0 };
        [LEFT + x, if t.top { TOP - 28.0 } else { TOP + SIZE[1] - 4.0 }]
    }

    /// Returns whether it stays open.
    pub fn buttons(&mut self, pad: &Pad, was: &Pad, dt: f32, sim: &mut Sim, blocks: &Blocks, bars: &mut Bars) -> bool {
        let hit = |f: fn(&Pad) -> bool| f(pad) && !f(was);
        self.touch = pad.touch;
        for (press, step) in [(hit(|p| p.r), 1), (hit(|p| p.l), TABS.len() - 1)] {
            if press {
                self.turn(blocks, bars, (self.tab + step) % TABS.len());
            }
        }
        let way = self.way.step(pad, was, dt);
        if way != [0, 0] {
            self.go(way);
        }
        // The right stick goes along the rows.
        let tilt = |p: &Pad| (p.look[1] > 0.6) as i32 - (p.look[1] < -0.6) as i32;
        if tilt(pad) != 0 && tilt(was) == 0 {
            self.row = (self.row as i32 + tilt(pad) * ROWS as i32).clamp(0, self.last_row() as i32) as usize;
        }
        let mut press = if hit(|p| p.cross) { Some(Press::Whole) } else if hit(|p| p.square) { Some(Press::Part) } else if hit(|p| p.triangle) { Some(Press::Quick) } else { None };
        if let Some([x, y]) = pad.touch {
            let (gx, gy) = (x / PX - LEFT, y / PX - TOP);
            // The bar at the side goes with the finger.
            if self.last_row() > 0 && (173.0..190.0).contains(&gx) && (16.0..132.0).contains(&gy) {
                self.row = ((gy - 25.0) / 95.0 * self.last_row() as f32).round().clamp(0.0, self.last_row() as f32) as usize;
                press = None;
            } else if was.touch.is_none() {
                press = None;
                if let Some(i) = TABS.iter().position(|t| { let c = Self::corner(t); (c[0]..c[0] + 26.0).contains(&(x / PX)) && (c[1]..c[1] + 32.0).contains(&(y / PX)) }) {
                    self.turn(blocks, bars, i);
                } else if self.page() == Page::Search && (80.0..170.0).contains(&gx) && (3.0..16.0).contains(&gy) {
                    self.asks = true;
                } else if let Some(p) = self.places().into_iter().find(|p| (0..2).all(|i| (-1.0..17.0).contains(&([gx, gy][i] - p.1[i])))) {
                    (self.at, press) = (p.0, Some(Press::Whole));
                } else if !(0.0..SIZE[0]).contains(&gx) || !(0.0..SIZE[1]).contains(&gy) {
                    // Beside the window one lets go of what one carries.
                    if !self.own.carried.empty() {
                        sim.throw(std::mem::take(&mut self.own.carried));
                    }
                }
            }
        }
        if let Some(how) = press {
            self.press(how, sim, blocks, bars);
        }
        if self.page() == Page::Search && hit(|p| p.select) {
            self.asks = true;
        }
        !(hit(|p| p.circle) || hit(|p| p.start))
    }
    fn go(&mut self, way: [i32; 2]) {
        if let Place::Cell(i) = self.at {
            let row = i / BAR;
            if way[1] > 0 && row == ROWS - 1 && self.row < self.last_row() {
                self.row += 1;
                return;
            }
            if way[1] < 0 && row == 0 {
                if self.row > 0 {
                    self.row -= 1;
                } else if self.page() == Page::Search {
                    self.asks = true;
                }
                return;
            }
        }
        let places = self.places();
        // The same search as in the other windows goes by numbers.
        let all: Vec<(At, [f32; 4])> = places.iter().enumerate().map(|(i, p)| (At::Slot(i), [p.1[0], p.1[1], 16.0, 16.0])).collect();
        let now = places.iter().position(|p| p.0 == self.at).unwrap_or(0);
        if let At::Slot(i) = toward(At::Slot(now), way, &all) {
            self.at = places[i].0;
        }
    }
    /// `CreativeModeInventoryScreen.slotClicked`.
    fn press(&mut self, how: Press, sim: &mut Sim, blocks: &Blocks, bars: &mut Bars) {
        match self.at {
            Place::Cell(i) if self.page() == Page::Saved && (how != Press::Whole || bars.get(self.row + i / BAR).is_none_or(Option::is_none)) => {
                let n = self.row + i / BAR;
                bars.resize(BAR, None);
                if how == Press::Quick {
                    if let Some(bar) = bars[n] {
                        sim.inventory.slots[..BAR].copy_from_slice(&bar);
                    }
                } else if how == Press::Part {
                    bars[n] = sim.inventory.slots[..BAR].try_into().ok();
                    self.kept = true;
                    self.fill(blocks, bars);
                }
            }
            Place::Cell(i) => {
                let (what, hand) = (self.cell(i), &mut self.own.carried);
                if how == Press::Quick {
                    // As a number key does it: a whole stack onto the bar, where there is room or into the hand.
                    if !what.empty() {
                        let to = sim.inventory.slots[..BAR].iter().position(Stack::empty).unwrap_or(sim.inventory.held);
                        sim.inventory.slots[to] = Stack { count: most(what.item), ..what };
                    }
                } else if !what.empty() && hand.like(&what) {
                    if how == Press::Whole {
                        hand.count = (hand.count + 1).min(most(hand.item));
                    } else {
                        hand.take(1);
                    }
                } else if !what.empty() && hand.empty() {
                    *hand = what;
                } else if how == Press::Whole {
                    *hand = Stack::default();
                } else {
                    hand.take(1);
                }
                if hand.count == 0 {
                    *hand = Stack::default();
                }
            }
            Place::Bin => {
                if how == Press::Quick {
                    // All one has goes.
                    let i = &mut sim.inventory;
                    i.slots.iter_mut().chain(&mut i.armor).chain([&mut i.off]).for_each(|s| *s = Stack::default());
                }
                self.own.carried = Stack::default();
            }
            Place::Slot(Slot::Bag(i)) if how == Press::Quick && self.page() != Page::Own => sim.inventory.slots[i] = Stack::default(),
            Place::Slot(s) => self.own.press(s, how, &mut sim.inventory, &mut sim.stores, &sim.book, blocks),
        }
    }

    pub fn draw(&self, r: &mut Renderer, room: Room, bars: &Bars) {
        let Room { sim, blocks, models, .. } = room;
        r.rect(0.0, 0.0, WIDTH as f32, HEIGHT as f32, [0, 0, 0, 130]);
        let page = self.page();
        let tab = |r: &mut Renderer, t: &Tab, on: bool| {
            let [x, y] = Self::corner(t);
            sprite(r, &format!("gui/sprites/container/creative_inventory/tab_{}_{}_{}", if t.top { "top" } else { "bottom" }, if on { "selected" } else { "unselected" }, t.column + 1), x * PX, y * PX, PX);
        };
        let icon = |r: &mut Renderer, t: &Tab| {
            let [x, y] = Self::corner(t);
            if let Some(i) = items::by_name(blocks, t.icon) {
                item(r, (x + 5.0) * PX, (y + if t.top { 9.0 } else { 7.0 }) * PX, 16.0 * PX, Stack::new(i, 1), sim, blocks, models);
            }
        };
        for (i, t) in TABS.iter().enumerate().filter(|t| t.0 != self.tab) {
            let _ = i;
            tab(r, t, false);
        }
        for t in TABS.iter().enumerate().filter(|t| t.0 != self.tab) {
            icon(r, t.1);
        }
        r.settle();
        let ground = match page {
            Page::Own => "gui/container/creative_inventory/tab_inventory",
            Page::Search => "gui/container/creative_inventory/tab_item_search",
            _ => "gui/container/creative_inventory/tab_items",
        };
        sprite(r, ground, LEFT * PX, TOP * PX, PX);
        let t = &TABS[self.tab];
        tab(r, t, true);
        icon(r, t);
        r.settle();
        if page != Page::Own {
            r.text((LEFT + 8.0) * PX, (TOP + 6.0) * PX, PX, t.name, DARK);
            let last = self.last_row();
            let y = if last > 0 { (95.0 * self.row as f32 / last as f32).floor() } else { 0.0 };
            sprite(r, if last > 0 { "gui/sprites/container/creative_inventory/scroller" } else { "gui/sprites/container/creative_inventory/scroller_disabled" }, (LEFT + 175.0) * PX, (TOP + 18.0 + y) * PX, PX);
        }
        if page == Page::Search {
            let mut word = self.word.clone();
            while width(&word, 1.0) > 78.0 {
                word.remove(0);
            }
            let blinks = (sim.ticks / 6).is_multiple_of(2);
            r.text((LEFT + 82.0) * PX, (TOP + 6.0) * PX, PX, &if blinks { format!("{word}_") } else { word }, WHITE);
        }
        let places = self.places();
        let on = places.iter().find(|p| p.0 == self.at).map_or([0.0; 2], |p| p.1).map(|v| v * PX);
        let on = [LEFT * PX + on[0], TOP * PX + on[1]];
        if page == Page::Own {
            let to = self.touch.unwrap_or([on[0] + 8.0 * PX, on[1] + 8.0 * PX]);
            bag::portrait(r, room, [(LEFT + 73.0) * PX, (TOP + 6.0) * PX, (LEFT + 105.0) * PX, (TOP + 49.0) * PX], 20.0 * PX, to, PX);
        }
        bag::glow(r, on[0], on[1], PX, false);
        for (p, at) in &places {
            let (x, y) = ((LEFT + at[0]) * PX, (TOP + at[1]) * PX);
            let what = match p {
                Place::Cell(i) => self.cell(*i),
                Place::Slot(s) => self.own.at(*s, &sim.inventory, &sim.stores),
                Place::Bin => Stack::default(),
            };
            if let (Place::Slot(s), true) = (p, what.empty()) {
                let empty = match s {
                    Slot::Armor(i) => ["helmet", "chestplate", "leggings", "boots"][*i],
                    Slot::Other => "shield",
                    _ => "",
                };
                if let Some(p) = art::named(&format!("gui/sprites/container/slot/{empty}")) {
                    r.picture_late(x, y, 16.0 * PX, 16.0 * PX, p);
                }
            }
            item(r, x, y, 16.0 * PX, what, sim, blocks, models);
        }
        r.settle();
        bag::glow(r, on[0], on[1], PX, true);
        let ill = bag::ills(r, sim, [(LEFT + SIZE[0] + 2.0) * PX, TOP * PX], PX, self.touch);
        if !self.own.carried.empty() {
            item(r, on[0] + 14.0, on[1] + 12.0, 16.0 * PX, self.own.carried, sim, blocks, models);
            r.settle();
        } else {
            let what = match self.at {
                Place::Cell(i) => self.cell(i),
                Place::Slot(s) => self.own.at(s, &sim.inventory, &sim.stores),
                Place::Bin => Stack::default(),
            };
            let (mut lines, inside) = bag::about(blocks, &what);
            if self.at == Place::Bin {
                lines.push(("Destroy Item".into(), WHITE));
            }
            if let (Place::Cell(i), Page::Saved) = (self.at, page) && bars.get(self.row + i / BAR).is_none_or(Option::is_none) {
                lines = vec![("Nothing saved here".into(), GREY), ("Square saves the bar you have".into(), WHITE)];
            }
            // Which tab it is from, where that is not plain to see.
            if !lines.is_empty() && !what.empty() && matches!(page, Page::Search | Page::Own) && let Some(p) = pack() {
                let name = what.name();
                let name = if name.is_empty() { items::name(blocks, what.item) } else { name.to_string() };
                for t in TABS.iter().rev() {
                    if let Page::Things(i) = t.page && p.tabs.get(i).is_some_and(|l| l.2.iter().any(|n| n.split('|').next() == Some(&name))) {
                        lines.insert(1, (t.name.into(), [85, 85, 255, 255]));
                    }
                }
            }
            bag::note(r, room, &lines, &inside, [on[0] + 16.0 * PX + 4.0, on[1] - 24.0]);
        }
        if let Some([x, y]) = self.touch {
            bag::note(r, room, &ill, &[], [x - 120.0, y + 30.0]);
        }
        let foot = match page {
            Page::Saved => "X take    Square save the bar here    Triangle load it    L / R tab    Circle close",
            Page::Search => "X take    Triangle whole stack to the bar    SELECT search    L / R tab    Circle close",
            Page::Own => "X take, put    Square half, one    Triangle send across    L / R tab    Circle close",
            Page::Things(_) => "X take    Square one less    Triangle whole stack to the bar    L / R tab    Right stick rows    Circle close",
        };
        r.text(24.0, HEIGHT as f32 - 16.0, 1.5, foot, WHITE);
    }
}
/// The saved bars as they are kept: a line for each, a stack after the other.
pub fn words(blocks: &Blocks, bars: &Bars) -> String {
    let line = |b: &Option<[Stack; BAR]>| b.map_or(String::new(), |b| b.iter().map(|s| if s.empty() { "-".into() } else { extra::write(blocks, s) }).collect::<Vec<_>>().join("\t"));
    bars.iter().map(line).collect::<Vec<_>>().join("\n")
}
pub fn read(blocks: &Blocks, text: &str) -> Bars {
    text.lines().take(BAR).map(|l| {
        let mut all = l.split('\t').map(|w| extra::read(blocks, w).unwrap_or_default());
        (!l.is_empty()).then(|| std::array::from_fn(|_| all.next().unwrap_or_default()))
    }).collect()
}
