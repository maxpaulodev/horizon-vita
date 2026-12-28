//! The screens one opens: the list of everything in creative mode, and the bag, crafting table, furnace, chest and
//! stonecutter with their slots, drawn as the game has them.
use crate::hud::{self, GREY, PANEL, WHITE, YELLOW, item, title, width};
use crate::platform::Pad;
use crate::render::{HEIGHT, Renderer, Sheet, WIDTH};
use horizon_vita_core::art::{self, Patch, Picture};
use horizon_vita_core::blocks::{Blocks, Kind as Block, Tool};
use horizon_vita_core::looks::{COLORS, TRADES};
use horizon_vita_core::wares;
use horizon_vita_core::mobs::{Mob, Species};
use horizon_vita_core::extra;
use horizon_vita_core::items::{self, BAR, Stack, Thing, most};
use horizon_vita_core::mesh::Models;
use horizon_vita_core::pack::pack;
use horizon_vita_core::sim::Sim;
use horizon_vita_core::window::{Bench, Kind, OFFERS, POWERS, Press, Shelf, Slot, Window};

const SLOT: f32 = 48.0;

/// Which way the buttons or the left stick point, again after a while and then faster.
#[derive(Clone, Debug, Default, PartialEq)]
struct Way {
    again: f32,
}
impl Way {
    fn step(&mut self, pad: &Pad, was: &Pad, dt: f32) -> [i32; 2] {
        self.again -= dt;
        let way = |p: &Pad| [(p.right || p.walk[0] > 0.6) as i32 - (p.left || p.walk[0] < -0.6) as i32, (p.down || p.walk[1] > 0.6) as i32 - (p.up || p.walk[1] < -0.6) as i32];
        let (now, before) = (way(pad), way(was));
        if now == [0, 0] || now == before && self.again > 0.0 {
            return [0, 0];
        }
        self.again = if now != before { 0.32 } else { 0.09 };
        now
    }
}

/// Everything there is, by what it is for.
const TABS: [&str; 8] = ["Building", "Nature", "Useful", "Tools", "Food", "Materials", "Mobs", "All"];
fn tab(blocks: &Blocks, id: u16) -> usize {
    if let Some(t) = Thing::of(id) {
        let (i, n) = (t.item(), t.name());
        return if t.egg().is_some() || n.ends_with("_spawn_egg") {
            6
        } else if i.food.is_some() {
            4
        } else if i.tool != Tool::None || i.armor.is_some() || i.lasts > 0 || n.ends_with("bucket") || n.ends_with("arrow") {
            3
        } else {
            5
        };
    }
    let i = blocks.get(id);
    match i.kind {
        Block::Plant | Block::Tall | Block::Sapling | Block::Leaves | Block::Cane | Block::Cactus => 1,
        Block::Table | Block::Furnace(_) | Block::Cutter | Block::Chest | Block::Bed | Block::Torch | Block::Lantern | Block::Ladder | Block::Tnt | Block::Farmland => 2,
        Block::Cake => 4,
        _ if i.boxes.is_empty() || i.block.ends_with("_ore") || i.block.ends_with("_log") || matches!(i.block, "grass_block" | "dirt" | "coarse_dirt" | "rooted_dirt" | "podzol" | "mycelium" | "mud" | "sand" | "red_sand" | "gravel" | "clay" | "ice" | "packed_ice" | "blue_ice" | "snow_block" | "snow" | "melon" | "pumpkin" | "cobweb" | "netherrack" | "soul_sand" | "soul_soil" | "moss_block" | "bedrock") => 1,
        _ => 0,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalog {
    tab: usize,
    at: usize,
    scroll: usize,
    way: Way,
    list: Vec<Stack>,
}
const COLUMNS: usize = 12;
const ROWS: usize = 7;
const TOP: f32 = 84.0;
impl Catalog {
    pub fn new(blocks: &Blocks) -> Self {
        let mut new = Self::default();
        new.turn(blocks, 0);
        new
    }
    /// The game's own tabs, where its pack is there.
    fn tabs() -> &'static [(String, String, Vec<String>)] {
        pack().map_or(&[], |p| &p.tabs)
    }
    fn count() -> usize {
        if Self::tabs().is_empty() { TABS.len() } else { Self::tabs().len() }
    }
    fn turn(&mut self, blocks: &Blocks, tab_: usize) {
        (self.tab, self.at, self.scroll) = (tab_, 0, 0);
        let one = |n: &String| {
            let (name, more) = n.split_once('|').unwrap_or((n, ""));
            Some(Stack { more: extra::parse(blocks, more), ..Stack::new(items::by_name(blocks, name)?, 1) })
        };
        self.list = match Self::tabs().get(tab_) {
            Some(t) => t.2.iter().filter_map(one).collect(),
            None => blocks.items.iter().copied().chain(Thing::all().map(Thing::id)).filter(|&i| tab_ == TABS.len() - 1 || tab(blocks, i) == tab_).map(|i| Stack::new(i, 1)).collect(),
        };
    }
    fn left() -> f32 {
        (WIDTH as f32 - COLUMNS as f32 * SLOT) / 2.0
    }
    /// Returns whether it stays open.
    pub fn buttons(&mut self, pad: &Pad, was: &Pad, dt: f32, sim: &mut Sim, blocks: &Blocks) -> bool {
        let hit = |f: fn(&Pad) -> bool| f(pad) && !f(was);
        for (press, step) in [(hit(|p| p.r), 1), (hit(|p| p.l), Self::count() - 1)] {
            if press {
                self.turn(blocks, (self.tab + step) % Self::count());
            }
        }
        let count = self.list.len().max(1);
        let way = self.way.step(pad, was, dt);
        if way != [0, 0] {
            let (x, y) = ((self.at % COLUMNS) as i32 + way[0], (self.at / COLUMNS) as i32 + way[1]);
            let rows = count.div_ceil(COLUMNS) as i32;
            self.at = ((y.rem_euclid(rows) * COLUMNS as i32 + x.rem_euclid(COLUMNS as i32)) as usize).min(count - 1);
        }
        // The right stick goes along the bar.
        let side = |p: &Pad| (p.look[0] > 0.6) as i32 - (p.look[0] < -0.6) as i32;
        if side(pad) != 0 && side(was) == 0 {
            sim.inventory.held = (sim.inventory.held as i32 + side(pad)).rem_euclid(BAR as i32) as usize;
        }
        let mut press = hit(|p| p.cross);
        if let (Some([x, y]), None) = (pad.touch, was.touch) {
            let left = Self::left();
            if let Some(slot) = hud::bar_slot([x, y]) {
                sim.inventory.held = slot;
            } else if y < TOP - 34.0 && y > 8.0 {
                let t = ((x - left) / (COLUMNS as f32 * SLOT / Self::count() as f32)).clamp(0.0, Self::count() as f32 - 1.0) as usize;
                self.turn(blocks, t);
            } else if x >= left && y >= TOP && x < left + COLUMNS as f32 * SLOT && y < TOP + ROWS as f32 * SLOT {
                let i = ((y - TOP) / SLOT) as usize * COLUMNS + ((x - left) / SLOT) as usize + self.scroll * COLUMNS;
                if i < self.list.len() {
                    (self.at, press) = (i, true);
                }
            }
        }
        let row = self.at / COLUMNS;
        self.scroll = self.scroll.clamp((row + 1).saturating_sub(ROWS), row);
        if press && let Some(&s) = self.list.get(self.at) {
            // Into the hand itself, so that the bar is laid out as one likes.
            sim.inventory.slots[sim.inventory.held] = Stack { count: most(s.item), ..s };
        }
        if hit(|p| p.square) {
            sim.inventory.slots[sim.inventory.held] = Stack::default();
        }
        !(hit(|p| p.circle) || hit(|p| p.triangle) || hit(|p| p.start))
    }
    pub fn draw(&self, r: &mut Renderer, sim: &Sim, blocks: &Blocks, models: &Models) {
        let left = Self::left();
        r.rect(left - 14.0, 6.0, COLUMNS as f32 * SLOT + 28.0, TOP + ROWS as f32 * SLOT + 26.0, PANEL);
        let n = Self::count();
        let wide = COLUMNS as f32 * SLOT / n as f32;
        for i in 0..n {
            let x = left + i as f32 * wide;
            if i == self.tab {
                r.rect(x, 9.0, wide - 2.0, 36.0, [80, 88, 116, 255]);
            }
            match Self::tabs().get(i) {
                Some(t) => {
                    if let Some(icon) = items::by_name(blocks, &t.1) {
                        item(r, x + (wide - 32.0) / 2.0, 11.0, 30.0, Stack::new(icon, 1), sim, blocks, models);
                    }
                }
                None => r.text(x + (wide - 2.0 - width(TABS[i], 1.0)) / 2.0, 21.0, 1.0, TABS[i], if i == self.tab { WHITE } else { GREY }),
            }
        }
        r.settle();
        if let Some(s) = self.list.get(self.at) {
            let name = hud::called(blocks, s);
            r.text(left, TOP - 30.0, 2.0, &name, hud::rarity(s));
            // What sets it apart from its like.
            let more = hud::lore(s, blocks).into_iter().map(|l| l.0).collect::<Vec<_>>().join(", ");
            r.text(left + width(&name, 2.0) + 12.0, TOP - 26.0, 1.5, &more, GREY);
        }
        let tab = Self::tabs().get(self.tab).map_or("", |t| &t.0);
        let of = format!("{tab}  {} / {}", self.at + 1, self.list.len());
        r.text(left + COLUMNS as f32 * SLOT - width(&of, 1.5), TOP - 26.0, 1.5, &of, GREY);
        for i in self.scroll * COLUMNS..self.list.len().min((self.scroll + ROWS) * COLUMNS) {
            let (x, y) = (left + (i % COLUMNS) as f32 * SLOT, TOP + (i / COLUMNS - self.scroll) as f32 * SLOT);
            hud::slot(r, x, y, i == self.at);
        }
        for i in self.scroll * COLUMNS..self.list.len().min((self.scroll + ROWS) * COLUMNS) {
            let (x, y) = (left + (i % COLUMNS) as f32 * SLOT, TOP + (i / COLUMNS - self.scroll) as f32 * SLOT);
            item(r, x + 8.0, y + 8.0, SLOT - 16.0, self.list[i], sim, blocks, models);
        }
        r.settle();
        r.text(left, TOP + ROWS as f32 * SLOT + 10.0, 1.5, "X to hand   L / R list   Right stick bar   Square empty   Circle close", GREY);
    }
}

/// Where the pointer is on a window: a slot, or a recipe of the list beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    Slot(usize),
    Recipe(usize),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hands {
    at: At,
    way: Way,
    /// What can be made of what one has, and the inventory that was worked out for.
    recipes: Vec<usize>,
    seen: Vec<(u16, u8)>,
    scroll: usize,
}
impl Default for Hands {
    fn default() -> Self {
        Self { at: At::Slot(0), way: Way::default(), recipes: Vec::new(), seen: Vec::new(), scroll: 0 }
    }
}
const ACROSS: usize = 7;
const DOWN: usize = 7;
/// The recipe list's corner.
const LIST: [f32; 2] = [24.0, 66.0];

/// Pixels to one of the game's: the six rows of a large chest need the room.
fn scale(w: &Window) -> f32 {
    if w.high() > 180 { 2.0 } else { 3.0 }
}
/// The window's corner on the screen.
fn corner(w: &Window) -> [f32; 2] {
    let px = scale(w);
    let y = ((HEIGHT as f32 - w.high() as f32 * px) / 2.0).floor();
    let free = WIDTH as f32 - w.wide() as f32 * px;
    [if book(w) { free - 24.0 } else { free / 2.0 }, y]
}
/// How large a slot is.
fn reach(s: Slot, w: &Window) -> [f32; 2] {
    match (s, w.kind) {
        (Slot::Offer(_), Kind::Bench(..)) => [108.0, 19.0],
        (Slot::Offer(_), _) => [86.0, 18.0],
        (Slot::Power(_), _) => [22.0; 2],
        (Slot::Name, _) => [110.0, 16.0],
        (Slot::Shape(_), Kind::Bench(..)) => [14.0; 2],
        _ => [16.0; 2],
    }
}
/// Whether it has the list of recipes beside it.
fn book(w: &Window) -> bool {
    matches!(w.kind, Kind::Bag | Kind::Table)
}
impl Hands {
    /// Starts on the player's own things.
    pub fn new(sim: &Sim) -> Self {
        let first = sim.window.as_ref().and_then(|w| w.slots().iter().position(|s| s.0 == Slot::Bag(sim.inventory.held)));
        Self { at: At::Slot(first.unwrap_or(0)), ..Self::default() }
    }
    fn look_up(&mut self, sim: &Sim) {
        let now: Vec<(u16, u8)> = sim.inventory.slots.iter().map(|s| (s.item, s.count)).collect();
        let Some(w) = sim.window.as_ref().filter(|w| book(w)) else { return };
        if now == self.seen {
            return;
        }
        let have: Vec<bool> = sim.book.sets.iter().map(|s| now.iter().any(|n| n.1 > 0 && s.contains(&n.0))).collect();
        let side = w.side() as u8;
        let all = sim.book.craft.iter().enumerate().filter(|(_, r)| {
            horizon_vita_core::recipes::Recipes::on(r, side) && r.cells.iter().all(|&c| c == horizon_vita_core::recipes::NONE || have[c as usize]) && sim.book.takes(r, &sim.inventory).is_some()
        });
        let mut made: Vec<u16> = Vec::new();
        self.recipes.clear();
        for (i, r) in all {
            // One way to make a thing is enough.
            if !made.contains(&r.makes.item) {
                made.push(r.makes.item);
                self.recipes.push(i);
            }
        }
        self.seen = now;
        if let At::Recipe(i) = self.at {
            self.at = if self.recipes.is_empty() { At::Slot(0) } else { At::Recipe(i.min(self.recipes.len() - 1)) };
        }
    }
    /// Returns whether it stays open.
    pub fn buttons(&mut self, pad: &Pad, was: &Pad, dt: f32, sim: &mut Sim, blocks: &Blocks) -> bool {
        let hit = |f: fn(&Pad) -> bool| f(pad) && !f(was);
        self.look_up(sim);
        let Some(mut w) = sim.window.take() else { return false };
        let mut slots = w.slots();
        let way = self.way.step(pad, was, dt);
        if let At::Slot(i) = self.at
            && let Some(&(Slot::Shape(n), _)) = slots.get(i)
            && let (rows, count) = if matches!(w.kind, Kind::Bench(..)) { (4, w.weaves.len()) } else { (3, w.shapes.len()) }
            && (way[1] > 0 && n / 4 == w.top + rows - 1 && n / 4 < (count - 1) / 4 || way[1] < 0 && n / 4 == w.top && w.top > 0)
        {
            // On to the shapes out of sight.
            w.top = (w.top as i32 + way[1]) as usize;
            let to = (n as i32 + way[1] * 4).min(count as i32 - 1) as usize;
            slots = w.slots();
            self.at = At::Slot(slots.iter().position(|s| s.0 == Slot::Shape(to)).unwrap_or(0));
        } else if let At::Slot(i) = self.at
            && !matches!(w.kind, Kind::Bench(..))
            && let Some(&(Slot::Offer(n), _)) = slots.get(i)
            && (way[1] > 0 && n + 1 == w.top + OFFERS && n + 1 < w.offers.len() || way[1] < 0 && n == w.top && n > 0)
        {
            w.top = (w.top as i32 + way[1]) as usize;
            slots = w.slots();
        } else if way != [0, 0] {
            self.go(way, &slots, w.high());
        }
        let mut press = if hit(|p| p.cross) { Some(Press::Whole) } else if hit(|p| p.square) { Some(Press::Part) } else if hit(|p| p.triangle) { Some(Press::Quick) } else { None };
        if let (Some([x, y]), None) = (pad.touch, was.touch) {
            let c = corner(&w);
            let px = scale(&w);
            let at = [(x - c[0]) / px, (y - c[1]) / px];
            if let Some(i) = slots.iter().position(|(s, p)| (0..2).all(|i| (-1.0..reach(*s, &w)[i] + 1.0).contains(&(at[i] - p[i] as f32)))) {
                (self.at, press) = (At::Slot(i), Some(Press::Whole));
            } else if book(&w) && x < LIST[0] + ACROSS as f32 * SLOT && y > LIST[1] {
                let i = self.scroll * ACROSS + ((y - LIST[1]) / SLOT) as usize * ACROSS + ((x - LIST[0]).max(0.0) / SLOT) as usize;
                if i < self.recipes.len() {
                    // The first touch shows what it takes, the second makes it.
                    press = (self.at == At::Recipe(i)).then_some(Press::Whole);
                    self.at = At::Recipe(i);
                }
            }
        }
        // `Q` and `F` of the keyboard: away with it, and into the other hand.
        if let (At::Slot(i), true) = (self.at, hit(|p| p.r)) {
            if !w.carried.empty() {
                sim.throw(std::mem::take(&mut w.carried));
            } else if let Some(t) = slots.get(i).and_then(|s| w.place(s.0, &mut sim.inventory, &mut sim.stores)) {
                let one = t.take(1);
                sim.throw(one);
                w.refresh(&sim.book, blocks);
            }
        }
        if let (At::Slot(i), true) = (self.at, hit(|p| p.l) && w.carried.empty()) {
            let mut other = sim.inventory.off;
            if let Some(t) = slots.get(i).filter(|s| matches!(s.0, Slot::Bag(_))).and_then(|s| w.place(s.0, &mut sim.inventory, &mut sim.stores)) {
                std::mem::swap(t, &mut other);
                sim.inventory.off = other;
            }
        }
        match (self.at, press) {
            (At::Slot(i), Some(how)) => {
                if let Some(s) = slots.get(i) {
                    w.press(s.0, how, &mut sim.inventory, &mut sim.stores, &sim.book, blocks);
                }
            }
            (At::Recipe(i), Some(how)) => {
                if let Some(r) = self.recipes.get(i).map(|&r| sim.book.craft[r].clone()) {
                    let times = if how == Press::Whole { 1 } else { (most(r.makes.item) / r.makes.count.max(1)).max(1) };
                    for _ in 0..times {
                        let Some(made) = sim.book.craft_from(&r, &mut sim.inventory, blocks) else { break };
                        let rest = sim.inventory.give(made);
                        if !rest.empty() {
                            let at = sim.eye();
                            sim.drop(rest, at);
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
        if let At::Slot(i) = self.at {
            // The stonecutter's shapes come and go.
            self.at = At::Slot(i.min(w.slots().len() - 1));
        }
        sim.window = Some(w);
        if hit(|p| p.circle) || hit(|p| p.start) {
            sim.shut();
            return false;
        }
        true
    }
    /// To the nearest slot that way; past the left edge to the recipes.
    fn go(&mut self, way: [i32; 2], slots: &[(Slot, [i32; 2])], high: i32) {
        match self.at {
            At::Recipe(i) => {
                let (x, y) = ((i % ACROSS) as i32 + way[0], (i / ACROSS) as i32 + way[1]);
                if x < 0 || y < 0 {
                    return;
                }
                if x >= ACROSS as i32 || way[0] > 0 && i + 1 >= self.recipes.len() {
                    let y = ((i / ACROSS - self.scroll) as i32) * high / DOWN as i32;
                    let near = (0..slots.len()).min_by_key(|&s| slots[s].1[0] + (slots[s].1[1] - y).abs() * 2);
                    self.at = At::Slot(near.unwrap_or(0));
                    return;
                }
                let to = y as usize * ACROSS + x as usize;
                if to < self.recipes.len() {
                    self.at = At::Recipe(to);
                } else if way[1] > 0 && y as usize <= (self.recipes.len() - 1) / ACROSS {
                    self.at = At::Recipe(self.recipes.len() - 1);
                }
                let row = y as usize;
                self.scroll = self.scroll.clamp((row + 1).saturating_sub(DOWN), row);
            }
            At::Slot(i) => {
                let from = slots[i.min(slots.len() - 1)].1;
                let far = |to: [i32; 2]| {
                    let d = [to[0] - from[0], to[1] - from[1]];
                    let (along, across) = (d[0] * way[0] + d[1] * way[1], (d[0] * way[1]).abs() + (d[1] * way[0]).abs());
                    (along > 0 && across <= along * 2 + 9).then_some(along + across * 2)
                };
                match (0..slots.len()).filter_map(|s| Some((far(slots[s].1)?, s))).min() {
                    Some((_, s)) => self.at = At::Slot(s),
                    None if way[0] < 0 && !self.recipes.is_empty() => {
                        let row = (from[1] * DOWN as i32 / high).max(0) as usize + self.scroll;
                        self.at = At::Recipe((row * ACROSS + ACROSS - 1).min(self.recipes.len() - 1));
                    }
                    None => {}
                }
            }
        }
    }

    pub fn draw(&self, r: &mut Renderer, sim: &Sim, blocks: &Blocks, models: &Models) {
        let Some(w) = &sim.window else { return };
        r.rect(0.0, 0.0, WIDTH as f32, HEIGHT as f32, [0, 0, 0, 130]);
        let ([left, top], px) = (corner(w), scale(w));
        let slots = w.slots();
        let own = pack().is_none();
        let special = match w.kind {
            Kind::Brew(_) => "brewing_stand",
            Kind::Mount(..) => "horse",
            Kind::Bench(_, b) => match b {
                Bench::Enchant => "enchanting_table",
                Bench::Anvil => "anvil",
                Bench::Grind => "grindstone",
                Bench::Smith => "smithing",
                Bench::Loom => "loom",
                Bench::Chart => "cartography_table",
                Bench::Beacon => "beacon",
            },
            _ => "",
        };
        let picture = match w.kind {
            Kind::Brew(_) | Kind::Mount(..) | Kind::Bench(..) => Picture::Bag,
            Kind::Bag => Picture::Bag,
            Kind::Table => Picture::Table,
            Kind::Chest(_, Some(_)) => Picture::Large,
            Kind::Chest(..) => Picture::Chest,
            Kind::Furnace(..) => Picture::Furnace,
            Kind::Cutter => Picture::Cutter,
            Kind::Trade(_) => Picture::Market,
            Kind::Shelf(_, Shelf::Nine) => Picture::Nine,
            Kind::Shelf(_, Shelf::Five) => Picture::Five,
            Kind::Shelf(..) => Picture::Chest,
        };
        const DARK: [u8; 4] = [64, 64, 64, 255];
        if own {
            r.rect(left, top, w.wide() as f32 * px, w.high() as f32 * px, [198, 198, 198, 255]);
            for (_, p) in &slots {
                r.rect(left + (p[0] - 1) as f32 * px, top + (p[1] - 1) as f32 * px, 17.5 * px, 17.5 * px, [139, 139, 139, 255]);
            }
        } else {
            let p = if special.is_empty() { None } else { art::named(&format!("gui/container/{special}")) };
            r.picture(left, top, w.wide() as f32 * px, w.high() as f32 * px, p.unwrap_or(art::picture(picture)));
        }
        let name = match w.kind {
            Kind::Bag => "",
            Kind::Table => "Crafting",
            Kind::Chest(_, Some(_)) => "Large Chest",
            Kind::Chest(..) => "Chest",
            Kind::Furnace(_, k) => ["Furnace", "Blast Furnace", "Smoker"][k as usize],
            Kind::Cutter => "Stonecutter",
            Kind::Trade(_) => "",
            Kind::Shelf(_, Shelf::Nine) => "Dispenser",
            Kind::Shelf(_, Shelf::Five) => "Hopper",
            Kind::Shelf(_, Shelf::Box) => "Shulker Box",
            Kind::Shelf(_, Shelf::Ender) => "Ender Chest",
            Kind::Shelf(_, Shelf::Hold) => "Chest",
            Kind::Brew(_) => "Brewing Stand",
            Kind::Mount(..) => "",
            Kind::Bench(_, b) => ["Enchant", "Repair & Name", "Repair & Disenchant", "Upgrade Gear", "Loom", "Cartography Table", ""][b as usize],
        };
        if let Kind::Trade(id) = w.kind {
            self.draw_trades(r, w, id, [left, top, px], sim, blocks, models);
        } else if w.kind == Kind::Bag {
            r.text(left + 97.0 * px, top + 8.0 * px, px, "Crafting", DARK);
            if !own {
                r.picture(left + 35.0 * px, top + 11.0 * px, 32.0 * px, 64.0 * px, art::picture(Picture::Me));
            }
        } else {
            let (x, y) = match w.kind {
                Kind::Table => (29.0, 6.0),
                Kind::Furnace(..) | Kind::Shelf(_, Shelf::Nine) | Kind::Brew(_) => ((176.0 - width(name, 1.0)) / 2.0, 6.0),
                Kind::Bench(_, Bench::Anvil) => (60.0, 6.0),
                Kind::Bench(_, Bench::Smith) => (44.0, 15.0),
                Kind::Bench(_, Bench::Chart) => (8.0, 4.0),
                _ => (8.0, 6.0),
            };
            r.text(left + x * px, top + y * px, px, name, DARK);
            r.text(left + 8.0 * px, top + (w.slots().iter().find(|s| s.0 == Slot::Bag(BAR)).map_or(84, |s| s.1[1]) - 11) as f32 * px, px, "Inventory", DARK);
        }
        if !own {
            self.draw_works(r, w, [left, top, px], sim, blocks, models);
        }
        if let Kind::Furnace(p, _) = w.kind
            && let Some(s) = sim.stores.get(&p)
        {
            let part = |a: i32, b: i32, most: f32| (a as f32 / b.max(1) as f32 * most).ceil().min(most);
            if s.burn > 0 {
                let high = (part(s.burn, s.burns, 13.0) + 1.0).min(14.0);
                r.part(left + 56.0 * px, top + (50.0 - high) * px, 14.0 * px, high * px, art::picture(Picture::Lit), [0.0, 1.0 - high / 14.0, 1.0, 1.0]);
            }
            let wide = part(s.cook, s.cooks, 24.0);
            r.part(left + 79.0 * px, top + 34.0 * px, wide * px, 16.0 * px, art::picture(Picture::Done), [0.0, 0.0, wide / 24.0, 1.0]);
        }
        if w.shapes.len() > 12 {
            // The bar beside the shapes, 41 pixels to go for its 15.
            let far = w.top as f32 / ((w.shapes.len() - 1) / 4 - 2) as f32;
            r.rect(left + 119.0 * px, top + (15.0 + far * 41.0).round() * px, 12.0 * px, 15.0 * px, [170, 170, 170, 255]);
        }
        for (s, p) in &slots {
            let (x, y) = (left + p[0] as f32 * px, top + p[1] as f32 * px);
            if let (Slot::Shape(n), Kind::Cutter) = (s, w.kind) {
                let on = w.chosen == Some(*n);
                r.rect(x, y - px, 16.0 * px, 18.0 * px, if on { [90, 96, 130, 255] } else { [170, 170, 170, 255] });
                r.rect(x + px, y, 14.0 * px, 16.0 * px, if on { [120, 128, 170, 255] } else { [139, 139, 139, 255] });
            }
        }
        for (s, p) in &slots {
            let (x, y) = (left + p[0] as f32 * px, top + p[1] as f32 * px);
            if matches!(s, Slot::Offer(_) | Slot::Power(_) | Slot::Name) || matches!((s, w.kind), (Slot::Shape(_), Kind::Bench(..))) {
                continue;
            }
            let what = w.at(*s, &sim.inventory, &sim.stores);
            if let (Slot::Armor(n), true, false) = (s, what.empty(), own) {
                r.picture_late(x, y, 16.0 * px, 16.0 * px, art::picture([Picture::Helmet, Picture::Chestplate, Picture::Leggings, Picture::Boots][*n]));
            }
            if what.empty() && !own && let Some(p) = hint(*s, w) {
                r.picture_late(x, y, 16.0 * px, 16.0 * px, p);
            }
            item(r, x, y, 16.0 * px, what, sim, blocks, models);
        }
        r.settle();
        if let At::Slot(i) = self.at
            && let Some((s, p)) = slots.get(i)
        {
            let [wide, high] = reach(*s, w);
            r.rect(left + p[0] as f32 * px, top + p[1] as f32 * px, wide * px, high * px, [255, 255, 255, if wide > 16.0 { 70 } else { 128 }]);
        }
        if book(w) {
            self.draw_book(r, sim, blocks, models);
        }
        // What one carries goes with the pointer, and the name of what is under it.
        if let At::Slot(i) = self.at
            && let Some((s, p)) = slots.get(i)
        {
            let (x, y) = (left + p[0] as f32 * px, top + p[1] as f32 * px);
            if !w.carried.empty() {
                item(r, x + 14.0, y + 12.0, 16.0 * px, w.carried, sim, blocks, models);
                r.settle();
            } else {
                let what = w.at(*s, &sim.inventory, &sim.stores);
                let mut lines = if what.empty() { Vec::new() } else { vec![(hud::called(blocks, &what), hud::rarity(&what))] };
                if !what.empty() {
                    lines.extend(hud::lore(&what, blocks));
                }
                lines.extend(told(*s, w));
                if !lines.is_empty() {
                    let wide = lines.iter().map(|l| width(&l.0, 2.0)).fold(0.0, f32::max) + 16.0;
                    // What a bundle holds, as little pictures.
                    let inside = if what.name().ends_with("bundle") { what.more.get().inside.len().min(12) } else { 0 };
                    let wide = if inside > 0 { wide.max(inside.min(6) as f32 * 36.0 + 12.0) } else { wide };
                    let high = lines.len() as f32 * 20.0 + 6.0 + inside.div_ceil(6) as f32 * 36.0;
                    let x = (x + reach(*s, w)[0] * px + 4.0).min(WIDTH as f32 - wide - 4.0).max(4.0);
                    let y = (y - 24.0).min(HEIGHT as f32 - high - 4.0).max(4.0);
                    r.rect(x - 2.0, y - 2.0, wide + 4.0, high + 4.0, [40, 0, 127, 200]);
                    r.rect(x, y, wide, high, [16, 0, 16, 245]);
                    for (i, (l, c)) in lines.iter().enumerate() {
                        r.text(x + 8.0, y + 5.0 + i as f32 * 20.0, 2.0, l, *c);
                    }
                    for i in 0..inside {
                        let s = what.more.get().inside[i].1;
                        item(r, x + 8.0 + (i % 6) as f32 * 36.0, y + lines.len() as f32 * 20.0 + 4.0 + (i / 6) as f32 * 36.0, 32.0, s, sim, blocks, models);
                    }
                    r.settle();
                }
            }
        }
        r.text(24.0, HEIGHT as f32 - 18.0, 1.5, if book(w) { "X take, put   Square half, one   Triangle send   R throw   L other hand" } else { "X take, put    Square half, one    Triangle send across    R throw away    L to the other hand    Circle close" }, WHITE);
    }
    /// What the tables have besides their slots.
    fn draw_works(&self, r: &mut Renderer, w: &Window, [left, top, px]: [f32; 3], sim: &Sim, blocks: &Blocks, models: &Models) {
        let named = |n: &str| art::named(&format!("gui/sprites/container/{n}"));
        let at = |x: f32, y: f32| (left + x * px, top + y * px);
        let put = |r: &mut Renderer, n: &str, x: f32, y: f32, wide: f32, high: f32| {
            if let Some(p) = named(n) {
                let (x, y) = at(x, y);
                r.picture(x, y, wide * px, high * px, p);
            }
        };
        let laid = |i: usize| !w.grid[i].empty();
        match w.kind {
            Kind::Brew(p) => {
                let Some(s) = sim.stores.get(&p) else { return };
                let fuel = (18 * s.burn.clamp(0, 20) + 19) / 20;
                if fuel > 0 && let Some(p) = named("brewing_stand/fuel_length") {
                    let (x, y) = at(60.0, 44.0);
                    r.part(x, y, fuel as f32 * px, 4.0 * px, p, [0.0, 0.0, fuel as f32 / 18.0, 1.0]);
                }
                if s.cook > 0 {
                    let high = (28.0 * (1.0 - s.cook as f32 / 400.0)).floor();
                    if high > 0.0 && let Some(p) = named("brewing_stand/brew_progress") {
                        let (x, y) = at(97.0, 16.0);
                        r.part(x, y, 9.0 * px, high * px, p, [0.0, 0.0, 1.0, high / 28.0]);
                    }
                    let high = [29.0, 24.0, 20.0, 16.0, 11.0, 6.0, 0.0][s.cook as usize / 2 % 7];
                    if high > 0.0 && let Some(p) = named("brewing_stand/bubbles") {
                        let (x, y) = at(63.0, 43.0 - high);
                        r.part(x, y, 12.0 * px, high * px, p, [0.0, 1.0 - high / 29.0, 1.0, 1.0]);
                    }
                }
            }
            Kind::Mount(id, n) => {
                let columns = n as f32 / 3.0;
                if n > 0 && let Some(p) = named("horse/chest_slots") {
                    let (x, y) = at(79.0, 17.0);
                    r.part(x, y, columns * 18.0 * px, 54.0 * px, p, [0.0, 0.0, columns / 5.0, 1.0]);
                }
                for (s, p) in w.slots() {
                    if matches!(s, Slot::Store(0 | 1)) {
                        put(r, "slot", p[0] as f32 - 1.0, p[1] as f32 - 1.0, 18.0, 18.0);
                    }
                }
                let Some(m) = sim.mobs.iter().find(|m| m.id == id) else { return };
                let name = if m.name.is_empty() { hud::spelled(m.species.name()) } else { m.name.clone() };
                let (x, y) = at(8.0, 6.0);
                r.text(x, y, px, &name, [64, 64, 64, 255]);
                let (x, y) = at(52.0, 66.0);
                figure(r, m, x, y, 17.0 * px * (1.6 / m.height()).min(1.0));
            }
            Kind::Bench(_, Bench::Anvil) => {
                put(r, if laid(0) { "anvil/text_field" } else { "anvil/text_field_disabled" }, 59.0, 20.0, 110.0, 16.0);
                let (x, y) = at(62.0, 24.0);
                let own = if w.title.is_empty() && laid(0) { hud::title(blocks, w.grid[0].item) } else { w.title.clone() };
                r.text(x, y, px, &own.chars().take(18).collect::<String>(), if w.title.is_empty() { GREY } else { WHITE });
                if (laid(0) || laid(1)) && w.made.empty() {
                    put(r, "anvil/error", 99.0, 45.0, 28.0, 21.0);
                }
                if w.cost > 0 {
                    let (text, fits) = if w.cost >= 40 && sim.survival { ("Too Expensive!".to_string(), false) } else { (format!("Enchantment Cost: {}", w.cost), !w.poor) };
                    if !w.made.empty() || !fits {
                        let (x, y) = at(168.0 - width(&text, 1.0) - 2.0, 69.0);
                        r.rect(x - 2.0 * px, y - 2.0 * px, (width(&text, 1.0) + 4.0) * px, 12.0 * px, [0, 0, 0, 80]);
                        r.text(x, y, px, &text, if fits { [128, 255, 32, 255] } else { [255, 96, 96, 255] });
                    }
                }
            }
            Kind::Bench(_, Bench::Grind) if (laid(0) || laid(1)) && w.made.empty() => put(r, "grindstone/error", 92.0, 31.0, 28.0, 21.0),
            Kind::Bench(_, Bench::Smith) if laid(0) && laid(1) && laid(2) && w.made.empty() => put(r, "smithing/error", 65.0, 46.0, 28.0, 21.0),
            Kind::Bench(_, Bench::Loom) => {
                let rows = w.weaves.len().div_ceil(4);
                let far = if rows > 4 { w.top as f32 / (rows - 4) as f32 } else { 0.0 };
                put(r, if rows > 4 { "loom/scroller" } else { "loom/scroller_disabled" }, 119.0, 13.0 + (41.0 * far).floor(), 12.0, 15.0);
                let base = w.grid[0].name_of(blocks);
                let ground = COLORS.iter().position(|c| base.strip_suffix("_banner") == Some(c)).unwrap_or(0);
                for (s, p) in w.slots() {
                    if let Slot::Shape(i) = s {
                        put(r, if w.chosen == Some(i) { "loom/pattern_selected" } else { "loom/pattern" }, p[0] as f32, p[1] as f32, 14.0, 14.0);
                        cloth(r, at(p[0] as f32 + 4.0, p[1] as f32 + 2.0), [5.0 * px, 10.0 * px], None, &[(w.weaves[i], 0)]);
                    }
                }
                if !w.made.empty() {
                    cloth(r, at(141.0, 8.0), [20.0 * px, 40.0 * px], Some(ground as u8), &w.made.more.get().layers);
                }
            }
            Kind::Bench(_, Bench::Chart) => {
                let map = sim.map_of(&w.grid[0]).and_then(|id| Some((id, sim.maps.get(&id)?)));
                let with = w.grid[1].name_of(blocks);
                match (map, with.as_str()) {
                    (Some(_), "map") => {
                        put(r, "cartography_table/duplicated_map", 83.0, 13.0, 50.0, 66.0);
                        put(r, "cartography_table/duplicated_map", 67.0, 29.0, 50.0, 66.0);
                    }
                    (Some(_), "paper") => put(r, "cartography_table/scaled_map", 67.0, 13.0, 66.0, 66.0),
                    (Some(_), "glass_pane") => {
                        put(r, "cartography_table/map", 67.0, 13.0, 66.0, 66.0);
                        put(r, "cartography_table/locked", 118.0, 60.0, 10.0, 14.0);
                    }
                    _ => put(r, "cartography_table/map", 67.0, 13.0, 66.0, 66.0),
                }
                if let Some((id, m)) = map && let Some(p) = r.chart(id, m) {
                    let (x, y) = at(71.0, 17.0);
                    r.picture(x, y, 58.0 * px, 58.0 * px, p);
                }
                if map.is_some() && laid(1) && w.made.empty() {
                    put(r, "cartography_table/error", 35.0, 31.0, 28.0, 21.0);
                }
            }
            Kind::Bench(_, Bench::Enchant) => {
                let have = sim.levels.level;
                let lapis = w.grid[1].count as i32;
                for i in 0..3 {
                    let y = 14.0 + i as f32 * 19.0;
                    let cost = w.prices[i];
                    if cost == 0 {
                        put(r, "enchanting_table/enchantment_slot_disabled", 60.0, y, 108.0, 19.0);
                        continue;
                    }
                    let fits = !sim.survival || have >= cost && lapis > i as i32;
                    let on = self.at == At::Slot(w.slots().iter().position(|s| s.0 == Slot::Offer(i)).unwrap_or(usize::MAX));
                    put(r, if !fits { "enchanting_table/enchantment_slot_disabled" } else if on { "enchanting_table/enchantment_slot_highlighted" } else { "enchanting_table/enchantment_slot" }, 60.0, y, 108.0, 19.0);
                    put(r, &format!("enchanting_table/level_{}{}", i + 1, if fits { "" } else { "_disabled" }), 61.0, y + 1.0, 16.0, 16.0);
                    // What is written there nobody can read.
                    let n = cost.to_string();
                    let (x, ty) = at(80.0, y + 2.0);
                    runes(r, x, ty, px, 86.0 - width(&n, 1.0), cost as u32 * 7919 + i as u32, if !fits { [52, 47, 37, 255] } else if on { [255, 255, 128, 255] } else { [104, 94, 74, 255] });
                    let (x, ty) = at(166.0 - width(&n, 1.0), y + 9.0);
                    r.text(x + px, ty + px, px, &n, [32, 63, 8, 255]);
                    r.text(x, ty, px, &n, if fits { [128, 255, 32, 255] } else { [64, 127, 16, 255] });
                }
            }
            Kind::Bench(_, Bench::Beacon) => {
                let center = |r: &mut Renderer, t: &str, x: f32| {
                    let (x, y) = at(x - width(t, 1.0) / 2.0, 10.0);
                    r.text(x, y, px, t, [224, 224, 224, 255]);
                };
                center(r, "Primary Power", 62.0);
                center(r, "Secondary Power", 169.0);
                for (s, p) in w.slots() {
                    let Slot::Power(i) = s else { continue };
                    let (x, y) = (p[0] as f32, p[1] as f32);
                    let (needs, chosen, icon) = match i {
                        0..=4 => (POWERS[i].0, w.powers[0] == POWERS[i].1 + 1, Some(POWERS[i].1)),
                        5 => (4, w.powers[1] == POWERS[5].1 + 1, Some(POWERS[5].1)),
                        // The first one, stronger.
                        6 if w.powers[0] > 0 => (4, w.powers[1] == w.powers[0], Some(w.powers[0] - 1)),
                        6 => continue,
                        _ => (0, false, None),
                    };
                    let fits = if i == 7 { laid(0) && w.powers[0] > 0 } else { w.level >= needs };
                    put(r, if !fits { "beacon/button_disabled" } else if chosen { "beacon/button_selected" } else { "beacon/button" }, x, y, 22.0, 22.0);
                    let icon = match icon {
                        Some(k) => art::named(&format!("mob_effect/{}", wares::effects()[k as usize].id)),
                        None => named("beacon/confirm"),
                    };
                    if let Some(p) = icon {
                        let (x, y) = at(x + 2.0, y + 2.0);
                        r.picture(x, y, 18.0 * px, 18.0 * px, p);
                    }
                }
                for (i, n) in ["netherite_ingot", "emerald", "diamond", "gold_ingot", "iron_ingot"].iter().enumerate() {
                    if let Some(t) = Thing::named(n) {
                        let (x, y) = at([20.0, 41.0, 62.0, 83.0, 104.0][i], 109.0);
                        item(r, x, y, 16.0 * px, Stack::new(t.id(), 1), sim, blocks, models);
                    }
                }
                r.settle();
            }
            _ => {}
        }
    }
    /// `MerchantScreen`: the trades on the left, his name and what he has learned over the places.
    fn draw_trades(&self, r: &mut Renderer, w: &Window, id: u32, [left, top, px]: [f32; 3], sim: &Sim, blocks: &Blocks, models: &Models) {
        const DARK: [u8; 4] = [64, 64, 64, 255];
        let who = sim.mobs.iter().find(|m| m.id == id);
        let deals = who.and_then(|m| m.deals.as_ref());
        let trade = who.map_or("", |m| if m.species == Species::WanderingTrader { "wandering_trader" } else { TRADES[m.second as usize % TRADES.len()] });
        let mut name = hud::spelled(trade);
        let learns = who.is_some_and(|m| m.species == Species::Villager);
        if let Some(d) = deals.filter(|_| learns) {
            name += " - ";
            name += ["Novice", "Apprentice", "Journeyman", "Expert", "Master"][d.level.clamp(1, 5) as usize - 1];
        }
        let text = |r: &mut Renderer, mid: f32, y: f32, t: &str| r.text(left + (mid - width(t, 1.0) / 2.0) * px, top + y * px, px, t, DARK);
        text(r, 49.0 + 138.0, 6.0, &name);
        text(r, 5.0 + 48.0, 6.0, "Trades");
        r.text(left + 107.0 * px, top + 73.0 * px, px, "Inventory", DARK);
        if let Some(d) = deals.filter(|d| learns && d.level < 5) {
            r.picture(left + 136.0 * px, top + 16.0 * px, 102.0 * px, 5.0 * px, art::picture(Picture::Skill0));
            r.part(left + 136.0 * px, top + 16.0 * px, 102.0 * d.part() * px, 5.0 * px, art::picture(Picture::Skill1), [0.0, 0.0, d.part(), 1.0]);
        }
        let shown = || w.offers.iter().enumerate().skip(w.top).take(OFFERS).map(|(i, o)| (i, o, top + (19 + (i - w.top) as i32 * 20) as f32 * px));
        for (i, o, y) in shown() {
            let on = w.chosen == Some(i);
            r.rect(left + 5.0 * px, y - px, 88.0 * px, 20.0 * px, [0, 0, 0, 255]);
            r.rect(left + 6.0 * px, y, 86.0 * px, 18.0 * px, if on { [120, 128, 170, 255] } else { [111, 111, 111, 255] });
            r.picture(left + 60.0 * px, y + 4.0 * px, 10.0 * px, 9.0 * px, art::picture(if o.out() { Picture::NoDeal } else { Picture::Deal }));
        }
        if w.offers.len() > OFFERS {
            let far = w.top as f32 / (w.offers.len() - OFFERS) as f32;
            r.rect(left + 94.0 * px, top + (18.0 + far * 113.0).round() * px, 6.0 * px, 27.0 * px, [170, 170, 170, 255]);
        }
        for (_, o, y) in shown() {
            let wants = Stack { count: o.price(w.trust), ..o.wants };
            for (x, s) in [(10.0, wants), (35.0, o.also), (73.0, o.gives)] {
                if !s.empty() {
                    item(r, left + x * px, y + px, 16.0 * px, s, sim, blocks, models);
                }
            }
        }
    }
    fn draw_book(&self, r: &mut Renderer, sim: &Sim, blocks: &Blocks, models: &Models) {
        let [left, top] = LIST;
        r.rect(left - 10.0, 16.0, ACROSS as f32 * SLOT + 20.0, HEIGHT as f32 - 44.0, PANEL);
        r.text(left, 26.0, 2.0, "You can make", YELLOW);
        if self.recipes.is_empty() {
            r.text(left, top + 8.0, 1.5, "Nothing yet. Wood is a good start:", GREY);
            r.text(left, top + 28.0, 1.5, "a log makes planks, planks a table.", GREY);
        }
        let shown = self.scroll * ACROSS..self.recipes.len().min((self.scroll + DOWN) * ACROSS);
        let corner = |n: usize| (left + (n % ACROSS) as f32 * SLOT, top + (n / ACROSS - self.scroll) as f32 * SLOT);
        for n in shown.clone() {
            let (x, y) = corner(n);
            hud::slot(r, x, y, self.at == At::Recipe(n));
        }
        for n in shown {
            let (x, y) = corner(n);
            item(r, x + 8.0, y + 8.0, SLOT - 16.0, sim.book.craft[self.recipes[n]].makes, sim, blocks, models);
        }
        r.settle();
        let At::Recipe(n) = self.at else { return };
        let Some(recipe) = self.recipes.get(n).map(|&i| &sim.book.craft[i]) else { return };
        let y = top + DOWN as f32 * SLOT + 8.0;
        r.text(left, y, 2.0, &title(blocks, recipe.makes.item), WHITE);
        // What it takes, each once with its number.
        let mut takes: Vec<Stack> = Vec::new();
        for item in sim.book.takes(recipe, &sim.inventory).into_iter().flatten() {
            match takes.iter_mut().find(|s| s.item == item) {
                Some(s) => s.count += 1,
                None => takes.push(Stack::new(item, 1)),
            }
        }
        for (i, s) in takes.iter().enumerate() {
            item(r, left + i as f32 * 40.0, y + 22.0, 32.0, *s, sim, blocks, models);
        }
        r.settle();
        r.text(left, y + 60.0, 1.5, "X makes it   Square many", GREY);
    }
}

/// The faint picture of what belongs on an empty place.
fn hint(s: Slot, w: &Window) -> Option<Patch> {
    let name = match (s, w.kind) {
        (Slot::Other, _) => "shield",
        (Slot::Store(0..=2), Kind::Brew(_)) => "potion",
        (Slot::Store(4), Kind::Brew(_)) => "brewing_fuel",
        (Slot::Store(0), Kind::Mount(..)) => "saddle",
        (Slot::Store(1), Kind::Mount(..)) => match w.who {
            Some(Species::Llama | Species::TraderLlama) => "llama_armor",
            Some(Species::Nautilus | Species::ZombieNautilus) => "nautilus_armor",
            _ => "horse_armor",
        },
        (Slot::Grid(1), Kind::Bench(_, Bench::Enchant)) => "lapis_lazuli",
        (Slot::Grid(i), Kind::Bench(_, Bench::Loom)) => ["banner", "dye", "banner_pattern"][i.min(2)],
        // What goes there comes and goes, as in the game.
        (Slot::Grid(0), Kind::Bench(_, Bench::Smith)) => "smithing_template_armor_trim",
        _ => return None,
    };
    art::named(&format!("gui/sprites/container/slot/{name}"))
}
/// What is told of places that hold nothing: an enchantment one can guess, an effect, a name.
fn told(s: Slot, w: &Window) -> Vec<(String, [u8; 4])> {
    match (s, w.kind) {
        (Slot::Offer(i), Kind::Bench(_, Bench::Enchant)) if w.prices[i] > 0 => {
            let clue = w.clues[i].map_or("?".into(), |(e, l)| format!("{} . . . ?", wares::enchants()[e as usize].title(l)));
            vec![(clue, WHITE), (format!("Needs level {}", w.prices[i]), GREY), (format!("Costs {} lapis and {} level{}", i + 1, i + 1, if i > 0 { "s" } else { "" }), GREY)]
        }
        (Slot::Power(i), _) => match i {
            0..=5 => vec![(hud::spelled(wares::effects()[POWERS[i].1 as usize].id), WHITE)],
            6 if w.powers[0] > 0 => vec![(format!("{} II", hud::spelled(wares::effects()[w.powers[0] as usize - 1].id)), WHITE)],
            7 => vec![("Done".into(), WHITE)],
            _ => Vec::new(),
        },
        (Slot::Name, _) => vec![("X writes a name".into(), WHITE)],
        _ => Vec::new(),
    }
}
/// A banner's cloth with its patterns, flat.
fn cloth(r: &mut Renderer, (x, y): (f32, f32), [w, h]: [f32; 2], ground: Option<u8>, layers: &[(u8, u8)]) {
    let tint = |c: u8| {
        let c = horizon_vita_core::looks::DYES[c as usize % 16];
        [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
    };
    let mut lay = |name: &str, color: [u8; 4]| {
        if let Some(p) = art::named(&format!("entity/banner/{name}")) {
            r.tinted(x, y, w, h, Patch(p.0 + 1, p.1 + 1, 20, 40), color);
        }
    };
    if let Some(g) = ground {
        lay("banner_base", tint(g));
    }
    for &(p, c) in layers {
        if let Some(n) = wares::lists().patterns.get(p as usize) {
            lay(n, tint(c));
        }
    }
}
/// Words of the enchanting table's own letters, by a number, as wide as there is room.
fn runes(r: &mut Renderer, x: f32, y: f32, px: f32, room: f32, seed: u32, color: [u8; 4]) {
    const WORDS: [&str; 24] = ["the", "elder", "scrolls", "klaatu", "berata", "niktu", "xyzzy", "bless", "curse", "light", "darkness", "fire", "air", "earth", "water", "hot", "dry", "cold", "wet", "ignite", "snuff", "embiggen", "twist", "shorten"];
    let Some(p) = art::named("font/ascii_sga") else { return };
    let mut n = seed;
    let (mut line, mut at) = (0.0, 0.0);
    for _ in 0..5 {
        n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let word = WORDS[(n >> 16) as usize % WORDS.len()];
        let wide = word.len() as f32 * 6.0;
        if at + wide > room {
            (line, at) = (line + 1.0, 0.0);
            if line > 1.0 {
                return;
            }
        }
        for c in word.bytes() {
            let q = Patch(p.0 + c as u16 % 16 * 8, p.1 + c as u16 / 16 * 8, 8, 8);
            r.tinted(x + at * px, y + line * 8.0 * px, 8.0 * px, 8.0 * px, q, color);
            at += 6.0;
        }
        at += 4.0;
    }
}
/// A mob as it stands, flat on the screen: its feet at a place, so many pixels to a block.
fn figure(r: &mut Renderer, m: &Mob, x: f32, y: f32, size: f32) {
    let (mut solid, mut glass) = (Vec::new(), Vec::new());
    let mut m = m.clone();
    (m.hurt, m.rider, m.mount) = (0, None, None);
    let s = m.shown(1.0);
    // Turned a little to the left, and looked down on.
    horizon_vita_core::models::mob(&mut solid, &mut glass, &m, s.at, 1.0, [1.0; 3]);
    let a = (s.yaw + 180.0 - 35.0).to_radians();
    let ((sin, cos), (nod, level)) = (a.sin_cos(), 0.25f32.sin_cos());
    let turn = |p: [f32; 3]| {
        let (x, z) = (p[0] * cos + p[2] * sin, -p[0] * sin + p[2] * cos);
        [x, p[1] * level + z * nod, z * level - p[1] * nod]
    };
    let mut all: Vec<([[f32; 3]; 4], &[horizon_vita_core::models::Vertex])> = solid.as_chunks::<4>().0.iter().map(|q| (q.each_ref().map(|v| turn(v.pos)), &q[..])).collect();
    // The farthest first.
    all.sort_by(|p, q| q.0.iter().map(|c| c[2]).sum::<f32>().total_cmp(&p.0.iter().map(|c| c[2]).sum::<f32>()));
    for (c, q) in all {
        r.quad(Sheet::Art, std::array::from_fn(|i| ([x + c[i][0] * size, y - c[i][1] * size], q[i].uv)), q[0].color);
    }
}
