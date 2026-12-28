//! Blocks that hold something of their own besides what the block's state tells (`BlockEntity`): signs, banners,
//! jukeboxes, lecterns, bookshelves, cauldrons, campfires, pots, brewing stands, beacons and the working tables.
use super::*;
use crate::effects::Effect;
use crate::enchant;
use crate::extra::{Extra, More};
use crate::looks::COLORS;
use crate::special;
use crate::wares;
use crate::window::{Bench, Kind as Screen};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fitting {
    /// The disc, the book, what lies in a pot.
    pub item: Stack,
    /// What the block's own item was besides: a banner's layers, a pot's sherds, a name.
    pub more: More,
    /// A sign's two sides: four lines each, their colour, and whether they glow.
    pub text: [[String; 4]; 2],
    pub ink: [u8; 2],
    pub glow: [bool; 2],
    pub waxed: bool,
    /// The page of a book that lies open; how long a campfire has cooked each thing; how far a brush has come.
    pub page: u16,
    pub cooks: [i32; 4],
    /// Ticks something still goes on: music.
    pub ticks: i32,
    /// The effects of a beacon, 1 and their place.
    pub powers: [u8; 2],
    /// The loot of a pot, or of sand that is brushed, that nobody has seen yet.
    pub table: String,
}
/// What the player is asked to write: the text of a sign's side, a page, a name.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Sign([i32; 3], usize),
    /// The held book's page.
    Page(usize),
    /// Its title, to sign it.
    Title,
    /// The name an anvil gives.
    Name,
}
fn sign(block: &str) -> bool {
    block.ends_with("_sign")
}

/// What a comparator reads of them (`getAnalogOutputSignal`).
pub fn reading_of(f: Option<&Fitting>, block: &str) -> Option<i32> {
    let f = f.filter(|f| !f.item.empty());
    Some(match block {
        "jukebox" => f.and_then(|f| f.item.info()?.disc.as_ref().map(|d| d.2 as i32)).unwrap_or(0),
        "lectern" => f.map_or(0, |f| {
            let n = f.item.more.get().pages.len();
            let part = if n > 1 { f.page as f32 / (n as f32 - 1.0) } else { 1.0 };
            (part * 14.0) as i32 + 1
        }),
        "decorated_pot" => f.map_or(0, |f| 1 + (f.item.count as f32 / items::most(f.item.item) as f32 * 14.0) as i32),
        _ => return None,
    })
}
impl Sim {
    fn fitting(&mut self, p: [i32; 3]) -> &mut Fitting {
        self.fittings.entry(p).or_default()
    }
    /// Which side of a sign the player stands before (`SignBlockEntity.isFacingFrontText`).
    fn side_of(&self, land: &dyn Land, p: [i32; 3], id: u16) -> usize {
        let b = land.blocks();
        let turn = match (b.property(id, "rotation"), b.property(id, "facing")) {
            (Some(r), _) => r.parse::<f32>().unwrap_or(0.0) * 22.5,
            (_, Some(f)) => match f { "south" => 0.0, "west" => 90.0, "north" => 180.0, _ => 270.0 },
            _ => 0.0,
        };
        let d = [self.player.pos[0] - p[0] as f64 - 0.5, self.player.pos[2] - p[2] as f64 - 0.5];
        let to = (d[1].atan2(d[0]) as f32).to_degrees() - 90.0;
        (mobs::wrap(to - turn).abs() > 90.0) as usize
    }
    /// The book on a lectern is turned to a page, which a comparator hears of.
    pub fn leaf(&mut self, land: &mut dyn Land, p: [i32; 3], page: usize) {
        self.fitting(p).page = page as u16;
        self.act(land, |r, l, t| r.blocks.update_neighbour_for_output_signal(l, t, crate::rules::at(p)));
    }
    /// It is taken off the lectern.
    pub fn take_book(&mut self, land: &mut dyn Land, p: [i32; 3]) {
        let f = self.fitting(p);
        let book = std::mem::take(&mut f.item);
        f.page = 0;
        self.alter(land, p, "has_book", "false");
        let rest = self.inventory.give(book);
        if !rest.empty() {
            let at = self.eye();
            self.drop(rest, at);
        }
    }
    /// What the keyboard gave.
    pub fn written(&mut self, ask: &Ask, text: &str) {
        match ask {
            Ask::Sign(p, side) => {
                let mut l = text.lines();
                let lines = std::array::from_fn(|_| l.next().unwrap_or("").chars().take(24).collect());
                self.fitting(*p).text[*side] = lines;
            }
            Ask::Page(i) => {
                let s = *self.inventory.hand_mut();
                *self.inventory.hand_mut() = s.with(|e| {
                    if e.pages.len() <= *i {
                        e.pages.resize(*i + 1, String::new());
                    }
                    e.pages[*i] = text.chars().take(1024).collect();
                });
                self.reading = Some((self.inventory.hand(), None));
            }
            Ask::Title => {
                let title = text.trim();
                let s = self.inventory.hand();
                if !title.is_empty() && s.name() == "writable_book" && let Some(t) = Thing::named("written_book") {
                    let new = Stack { more: s.more, ..Stack::new(t.id(), 1) }.with(|e| {
                        (e.name, e.author) = (title.chars().take(15).collect(), "Player".into());
                        while e.pages.last().is_some_and(String::is_empty) {
                            e.pages.pop();
                        }
                    });
                    *self.inventory.hand_mut() = new;
                }
                self.reading = None;
            }
            Ask::Name => {
                if let Some(w) = &mut self.window {
                    w.title = text.chars().take(50).collect();
                    w.stale = true;
                }
            }
        }
    }

    /// A block that is used with a thing in the hand, or without one. `None`: it is no such block or does nothing with
    /// that; then the block's own rules and the thing's own use come.
    pub(super) fn furnish(&mut self, land: &mut dyn Land, h: Hit, held: Stack, id: u16, block: &str) -> Option<bool> {
        let p = h.at;
        let name = if held.empty() { String::new() } else { items::name(land.blocks(), held.item) };
        let name = name.as_str();
        let at = middle(p);
        if sign(block) {
            let side = self.side_of(land, p, id);
            let f = self.fittings.entry(p).or_default();
            if f.waxed {
                self.say("block.sign.waxed_interact_fail", at, 1.0, 1.0);
                return Some(true);
            }
            if let Some(d) = special::dye(name) {
                if f.ink[side] == d {
                    return Some(false);
                }
                f.ink[side] = d;
                self.say("item.dye.use", at, 1.0, 1.0);
            } else if name == "glow_ink_sac" && !f.glow[side] {
                f.glow[side] = true;
                self.say("item.glow_ink_sac.use", at, 1.0, 1.0);
            } else if name == "ink_sac" && f.glow[side] {
                f.glow[side] = false;
                self.say("item.ink_sac.use", at, 1.0, 1.0);
            } else if name == "honeycomb" {
                f.waxed = true;
                self.signal(land, 3003, p, 0);
                self.say("item.honeycomb.wax_on", at, 1.0, 1.0);
            } else {
                if land.blocks().item(name).is_some_and(|_| name.ends_with("_hanging_sign")) && block.ends_with("_hanging_sign") {
                    return None;
                }
                self.ask = Some((Ask::Sign(p, side), self.fitting(p).text[side].join("\n").trim_end().to_string()));
                return Some(true);
            }
            self.swap("");
            return Some(true);
        }
        match block {
            "jukebox" => {
                let f = self.fitting(p);
                if !f.item.empty() {
                    let disc = std::mem::take(&mut f.item);
                    f.ticks = 0;
                    self.drop(disc, [at[0], at[1] + 0.7, at[2]]);
                    self.sounds.push(Heard { sound: Sound::Hush, at, volume: 0.0, pitch: 1.0 });
                    self.alter(land, p, "has_record", "false");
                    return Some(true);
                }
                let (sound, ticks, _) = held.info()?.disc.as_ref()?;
                f.item = Stack { count: 1, ..held };
                f.ticks = *ticks;
                self.say(sound.as_str(), at, 4.0, 1.0);
                self.alter(land, p, "has_record", "true");
                self.notice = Some(std::borrow::Cow::Owned(format!("Now Playing: {}", wares::title(name.trim_start_matches("music_disc_")))));
                self.swap("");
                Some(true)
            }
            "lectern" => {
                let sneaking = self.sneaking;
                let f = self.fitting(p);
                if !f.item.empty() {
                    let book = f.item;
                    if sneaking && held.empty() {
                        f.item = Stack::default();
                        f.page = 0;
                        self.trade_one(book);
                        self.alter(land, p, "has_book", "false");
                    } else {
                        self.reading = Some((book, Some(p)));
                    }
                    return Some(true);
                }
                if !matches!(name, "written_book" | "writable_book") {
                    return None;
                }
                f.item = Stack { count: 1, ..held };
                f.page = 0;
                self.say("item.book.put", at, 1.0, 1.0);
                self.alter(land, p, "has_book", "true");
                self.swap("");
                Some(true)
            }
            "chiseled_bookshelf" => {
                let slot = self.slot_at(land, &h, id, 3, 2)?;
                let books = matches!(name, "book" | "written_book" | "writable_book" | "enchanted_book" | "knowledge_book");
                let s = self.stores.entry(p).or_insert_with(|| Store::new(false, 6));
                let there = std::mem::take(&mut s.items[slot]);
                if there.empty() {
                    if !books {
                        return if held.empty() { Some(true) } else { None };
                    }
                    s.items[slot] = Stack { count: 1, ..held };
                    self.say(if name == "enchanted_book" { "block.chiseled_bookshelf.insert.enchanted" } else { "block.chiseled_bookshelf.insert" }, at, 1.0, 1.0);
                    self.swap("");
                } else {
                    self.say(if there.name() == "enchanted_book" { "block.chiseled_bookshelf.pickup.enchanted" } else { "block.chiseled_bookshelf.pickup" }, at, 1.0, 1.0);
                    let rest = self.inventory.give(there);
                    if !rest.empty() {
                        self.drop(rest, at);
                    }
                }
                let full = there.empty();
                self.alter(land, p, &format!("slot_{slot}_occupied"), if full { "true" } else { "false" });
                Some(true)
            }
            b if b.ends_with("_shelf") && b != "chiseled_bookshelf" => {
                // `ShelfBlock.useItemOn`: what is held and what lies there change places.
                let slot = self.slot_at(land, &h, id, 3, 1)?;
                let s = self.stores.entry(p).or_insert_with(|| Store::new(false, 3));
                let there = std::mem::replace(&mut s.items[slot], held);
                if there.empty() && held.empty() {
                    return None;
                }
                *self.inventory.hand_mut() = there;
                self.say(if held.empty() { "block.shelf.take_item" } else if there.empty() { "block.shelf.place_item" } else { "block.shelf.single_swap" }, at, 1.0, 1.0);
                self.stir(p);
                Some(true)
            }
            "decorated_pot" => {
                self.open_pot(land, p);
                let f = self.fitting(p);
                let fits = !held.empty() && (f.item.empty() || f.item.like(&held) && f.item.count < items::most(held.item));
                if fits {
                    if f.item.empty() { f.item = Stack { count: 1, ..held } } else { f.item.count += 1 }
                    let full = f.item.count as f32 / items::most(held.item) as f32;
                    self.say("block.decorated_pot.insert", at, 1.0, 0.7 + 0.5 * full);
                    self.dust(Bit::DustPlume, [at[0], at[1] + 0.7, at[2]], 0.0, 7);
                    self.swap("");
                } else {
                    self.say("block.decorated_pot.insert_fail", at, 1.0, 1.0);
                }
                Some(true)
            }
            "cauldron" | "water_cauldron" | "lava_cauldron" | "powder_snow_cauldron" => self.stew(land, p, id, block, held, name),
            "campfire" | "soul_campfire" => {
                let cooked = held.empty() || !self.book.cook[2].contains_key(&held.item) || held.info().is_none_or(|i| i.food.is_none() && name != "kelp" && name != "potato");
                if cooked {
                    return None;
                }
                let s = self.stores.entry(p).or_insert_with(|| Store::new(false, 4));
                let i = s.items.iter().position(Stack::empty)?;
                s.items[i] = Stack { count: 1, ..held };
                self.fitting(p).cooks[i] = 0;
                self.swap("");
                Some(true)
            }
            "brewing_stand" => {
                self.stores.entry(p).or_insert_with(|| Store::new(false, 5));
                self.window = Some(Window::new(Screen::Brew(p)));
                Some(true)
            }
            "enchanting_table" | "grindstone" | "smithing_table" | "loom" | "cartography_table" | "beacon" => {
                if block == "enchanting_table" {
                    self.fitting(p);
                }
                let bench = match block {
                    "enchanting_table" => Bench::Enchant,
                    "grindstone" => Bench::Grind,
                    "smithing_table" => Bench::Smith,
                    "loom" => Bench::Loom,
                    "beacon" => Bench::Beacon,
                    _ => Bench::Chart,
                };
                let mut w = Window::new(Screen::Bench(p, bench));
                if bench == Bench::Beacon {
                    w.powers = self.fitting(p).powers;
                    w.level = self.pyramid(land, p);
                }
                self.window = Some(w);
                Some(true)
            }
            "anvil" | "chipped_anvil" | "damaged_anvil" => {
                self.window = Some(Window::new(Screen::Bench(p, Bench::Anvil)));
                Some(true)
            }
            "pumpkin" if name == "shears" && h.face >= 2 => {
                // `PumpkinBlock.useItemOn`.
                let facing = ["down", "up", "north", "south", "west", "east"][h.face];
                let new = land.blocks().state(&format!("carved_pumpkin[facing={facing}]"))?;
                self.change(land, p, new);
                self.say("block.pumpkin.carve", at, 1.0, 1.0);
                for f in crate::loot::from("carve/pumpkin", &Default::default(), &mut self.random) {
                    if let Some(s) = f.stack(land.blocks()) {
                        self.drop(s, middle(place::beside(p, h.face)));
                    }
                }
                self.wear(1);
                Some(true)
            }
            "spawner" => {
                let who = held.thing().and_then(Thing::egg)?;
                self.set_lair(p, who);
                self.swap("");
                Some(true)
            }
            b if b.ends_with("_banner") && name == "filled_map" => {
                let label = self.fitting(p).more.get().name.clone();
                Some(self.mark_banner(&held, p, b, &label))
            }
            "respawn_anchor" => {
                // Out of the nether it blows up once it has a charge.
                if name == "glowstone" || land.blocks().property(id, "charges") == Some("0") {
                    return None;
                }
                self.change(land, p, 0);
                self.explode(land, at, 5.0);
                Some(true)
            }
            _ => None,
        }
    }
    /// Sets one property of a block.
    fn alter(&mut self, land: &mut dyn Land, p: [i32; 3], key: &str, to: &str) {
        if let Some(id) = land.block(p[0], p[1], p[2]) && let Some(new) = land.blocks().alter(id, &[(key, to)]).filter(|&n| n != id) {
            self.set(land, p, new);
        }
        self.act(land, |r, l, t| r.blocks.update_neighbour_for_output_signal(l, t, crate::rules::at(p)));
    }
    /// `SelectableSlotContainer.getHitSlot`: which of so many places on its front is pointed at.
    fn slot_at(&self, land: &dyn Land, h: &Hit, id: u16, wide: usize, high: usize) -> Option<usize> {
        let facing = land.blocks().property(id, "facing")?;
        let face = ["down", "up", "north", "south", "west", "east"].iter().position(|f| *f == facing)?;
        if h.face != face {
            return None;
        }
        let on = [h.point[0] - h.at[0] as f64, h.point[1] - h.at[1] as f64, h.point[2] - h.at[2] as f64];
        let x = match facing { "north" => 1.0 - on[0], "south" => on[0], "west" => on[2], _ => 1.0 - on[2] };
        let col = ((x * wide as f64) as usize).min(wide - 1);
        let row = (((1.0 - on[1]) * high as f64) as usize).min(high - 1);
        Some(row * wide + col)
    }

    /// `CauldronInteraction`.
    fn stew(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16, block: &str, held: Stack, name: &str) -> Option<bool> {
        let at = middle(p);
        let level: u8 = land.blocks().property(id, "level").and_then(|l| l.parse().ok()).unwrap_or(0);
        let full = |k: &str| land.blocks().state(k);
        let fill = |s: &mut Self, land: &mut dyn Land, to: u16, sound: &'static str| {
            s.set(land, p, to);
            s.say(sound, at, 1.0, 1.0);
        };
        let water = |n: u8| if n == 0 { land.blocks().state("cauldron") } else { land.blocks().state(&format!("water_cauldron[level={n}]")) };
        match name {
            "water_bucket" => {
                let to = water(3)?;
                fill(self, land, to, "item.bucket.empty");
                self.swap("bucket");
            }
            "lava_bucket" => {
                let to = full("lava_cauldron")?;
                fill(self, land, to, "item.bucket.empty_lava");
                self.swap("bucket");
            }
            "powder_snow_bucket" => {
                let to = full("powder_snow_cauldron[level=3]")?;
                fill(self, land, to, "item.bucket.empty_powder_snow");
                self.swap("bucket");
            }
            "bucket" => {
                let (got, sound) = match block {
                    "lava_cauldron" => ("lava_bucket", "item.bucket.fill_lava"),
                    "water_cauldron" if level == 3 => ("water_bucket", "item.bucket.fill"),
                    "powder_snow_cauldron" if level == 3 => ("powder_snow_bucket", "item.bucket.fill_powder_snow"),
                    _ => return None,
                };
                let to = full("cauldron")?;
                fill(self, land, to, sound);
                self.swap(got);
            }
            "glass_bottle" if block == "water_cauldron" => {
                let to = water(level - 1)?;
                fill(self, land, to, "item.bottle.fill");
                let new = self.made(land.blocks(), "potion", 1, Extra { potion: wares::potion("water"), ..Default::default() });
                self.trade_one(new);
            }
            "potion" if held.more.get().potion == wares::potion("water") && matches!(block, "cauldron" | "water_cauldron") && level < 3 => {
                let to = water(level + 1)?;
                fill(self, land, to, "item.bottle.empty");
                self.swap("glass_bottle");
            }
            _ if block == "water_cauldron" => {
                let e = held.more.get();
                let new = if e.color > 0 {
                    Stack { count: 1, ..held }.with(|e| e.color = 0)
                } else if name.ends_with("_banner") && !e.layers.is_empty() {
                    Stack { count: 1, ..held }.with(|e| _ = e.layers.pop())
                } else if name.ends_with("_shulker_box") {
                    Stack { item: items::by_name(land.blocks(), "shulker_box")?, count: 1, ..held }
                } else {
                    return None;
                };
                let to = water(level - 1)?;
                self.set(land, p, to);
                self.trade_one(new);
            }
            _ => return None,
        }
        self.stir(p);
        Some(true)
    }

    /// A pot of the game's own buildings gets its thing when somebody first looks for it.
    fn open_pot(&mut self, land: &mut dyn Land, p: [i32; 3]) {
        let table = std::mem::take(&mut self.fitting(p).table);
        let table = if table.is_empty() { land.unlock(p) } else { Some(table) };
        if let Some(t) = table {
            let got = self.treasure(land, &t, p);
            self.fitting(p).item = got.first().copied().unwrap_or_default();
        }
    }
    /// `BrushItem.onUseTick`, `BrushableBlockEntity.brush`: ten strokes bring to light what is in it.
    pub(super) fn brush(&mut self, land: &mut dyn Land, ticks: i32) {
        let Some(h) = self.hit else {
            self.drawing = 0;
            return;
        };
        if ticks % 10 != 5 {
            return;
        }
        let p = h.at;
        let Some(id) = land.block(p[0], p[1], p[2]) else { return };
        let block = land.blocks().get(id).block;
        self.scraps(land.blocks(), if land.blocks().get(id).boxes.is_empty() { "dirt" } else { block }, h.point, 0.1, 6);
        let kind = match block {
            "suspicious_sand" => "item.brush.brushing.sand",
            "suspicious_gravel" => "item.brush.brushing.gravel",
            _ => {
                self.say("item.brush.brushing.generic", middle(p), 1.0, 1.0);
                return;
            }
        };
        self.say(kind, middle(p), 1.0, 1.0);
        let table = land.unlock(p);
        let f = self.fitting(p);
        if let Some(t) = table {
            f.table = t;
        }
        f.page += 1;
        let n = f.page;
        f.ticks = 40;
        if n >= 10 {
            let table = std::mem::take(&mut f.table);
            let kept = std::mem::take(&mut f.item);
            self.fittings.remove(&p);
            let got = if kept.empty() && !table.is_empty() { self.treasure(land, &table, p) } else { vec![kept] };
            let to = if block == "suspicious_sand" { "sand" } else { "gravel" };
            if let Some(new) = land.blocks().state(to) {
                self.set(land, p, new);
            }
            self.signal(land, 2001, p, id as i32);
            let out = place::beside(p, h.face);
            for s in got.into_iter().filter(|s| !s.empty()) {
                self.drop(s, [out[0] as f64 + 0.5, out[1] as f64 + 0.3, out[2] as f64 + 0.5]);
            }
            self.wear(1);
        } else {
            let dusted = match n { 0 => 0, 1..=2 => 1, 3..=5 => 2, _ => 3 };
            self.alter(land, p, "dusted", &dusted.to_string());
        }
    }

    /// `BlockEntityTicker`s of all these.
    pub(super) fn keep_shop(&mut self, land: &mut dyn Land) {
        let me = self.player.pos;
        let near = |p: &[i32; 3]| (p[0] as f64 - me[0]).abs().max((p[2] as f64 - me[2]).abs()) < 112.0;
        let ticks = self.ticks;
        let mut over = Vec::new();
        for (p, f) in self.fittings.iter_mut().filter(|f| near(f.0)) {
            if f.ticks > 0 {
                f.ticks -= 1;
                if f.ticks == 0 {
                    over.push(*p);
                }
            }
        }
        for p in over {
            // The music is over, or the sand settles again.
            if self.fittings.get(&p).is_some_and(|f| f.item.empty() && f.page > 0) {
                self.fittings.entry(p).and_modify(|f| f.page = 0);
                self.alter(land, p, "dusted", "0");
            }
            self.stir(p);
        }
        // Notes over what plays.
        if ticks.is_multiple_of(20) {
            let all: Vec<[i32; 3]> = self.fittings.iter().filter(|f| f.1.ticks > 0 && !f.1.item.empty() && near(f.0)).map(|f| *f.0).collect();
            for p in all {
                let hue = self.random.float();
                self.puff(Puff::tinted(Bit::Note, crate::special::DYES[(hue * 15.0) as usize]), [p[0] as f64 + 0.5, p[1] as f64 + 1.2, p[2] as f64 + 0.5], [0.0; 3]);
            }
        }
        let fires: Vec<[i32; 3]> = self.stores.iter().filter(|s| s.1.items.len() == 4 && near(s.0)).map(|s| *s.0).collect();
        for p in fires {
            self.roast(land, p);
        }
        let stands: Vec<[i32; 3]> = self.stores.iter().filter(|s| s.1.items.len() == 5 && s.0[1] > craft::HOLD && near(s.0) && land.info(s.0[0], s.0[1], s.0[2]).is_some_and(|i| i.block == "brewing_stand")).map(|s| *s.0).collect();
        for p in stands {
            self.brew(land, p);
        }
        if ticks.is_multiple_of(80) {
            let beacons: Vec<([i32; 3], [u8; 2])> = self.fittings.iter().filter(|f| f.1.powers[0] > 0 && near(f.0)).map(|f| (*f.0, f.1.powers)).collect();
            for (p, powers) in beacons {
                self.shine(land, p, powers);
            }
        }
    }
    /// `CampfireBlockEntity.cookTick`.
    fn roast(&mut self, land: &mut dyn Land, p: [i32; 3]) {
        let Some(id) = land.block(p[0], p[1], p[2]).filter(|&b| land.blocks().get(b).block.ends_with("campfire")) else { return };
        let lit = land.blocks().property(id, "lit") == Some("true");
        let mut done = Vec::new();
        let f = self.fittings.entry(p).or_default();
        let Some(s) = self.stores.get_mut(&p) else { return };
        for i in 0..4 {
            if s.items[i].empty() {
                f.cooks[i] = 0;
                continue;
            }
            f.cooks[i] = if lit { f.cooks[i] + 1 } else { (f.cooks[i] - 2).max(0) };
            if f.cooks[i] >= 600 {
                f.cooks[i] = 0;
                let raw = std::mem::take(&mut s.items[i]);
                done.push(self.book.cook[2].get(&raw.item).map_or(raw, |c| c.0));
            }
        }
        done.into_iter().for_each(|s| self.drop(s, middle(p)));
        if lit && self.random.int(20) == 0 && self.stores.get(&p).is_some_and(|s| s.items.iter().any(|i| !i.empty())) {
            self.puff(Bit::Smoke, [p[0] as f64 + 0.5, p[1] as f64 + 0.6, p[2] as f64 + 0.5], [0.0; 3]);
        }
    }
    /// `BrewingStandBlockEntity.serverTick`: `burn` is what is left of the powder, `cook` the ticks still to go.
    fn brew(&mut self, land: &mut dyn Land, p: [i32; 3]) {
        let Some(s) = self.stores.get_mut(&p) else { return };
        if s.burn <= 0 && s.items[4].name() == "blaze_powder" {
            s.burn = 20;
            s.items[4].take(1);
        }
        let what = |blocks: &Blocks, bottle: &Stack, by: &Stack| -> Option<Stack> {
            if bottle.empty() || by.empty() {
                return None;
            }
            let e = bottle.more.get();
            let reagent = items::name(blocks, by.item);
            let b = wares::book().brews.iter().find(|b| b.from.0 == bottle.name() && b.from.1 == e.potion && b.by.contains(&reagent))?;
            Some(Stack { item: Thing::named(&b.to.0)?.id(), ..*bottle }.with(|e| e.potion = b.to.1))
        };
        let blocks = land.blocks();
        let any = (0..3).any(|i| what(blocks, &s.items[i], &s.items[3]).is_some());
        let mut done = false;
        if s.cook > 0 {
            s.cook -= 1;
            if !any || s.cooks != s.items[3].item as i32 {
                s.cook = 0;
            } else if s.cook == 0 {
                let by = s.items[3];
                for i in 0..3 {
                    if let Some(new) = what(blocks, &s.items[i], &by) {
                        s.items[i] = new;
                    }
                }
                let left = by.info().map(|i| i.leaves.clone()).unwrap_or_default();
                s.items[3].take(1);
                if s.items[3].empty() && let Some(t) = Thing::named(&left) {
                    s.items[3] = Stack::new(t.id(), 1);
                }
                done = true;
            }
        } else if any && s.burn > 0 {
            s.burn -= 1;
            (s.cook, s.cooks) = (400, s.items[3].item as i32);
        }
        let has: [bool; 3] = std::array::from_fn(|i| !s.items[i].empty());
        if done {
            self.say("block.brewing_stand.brew", middle(p), 1.0, 1.0);
        }
        let Some(id) = land.block(p[0], p[1], p[2]) else { return };
        let word = |b: bool| if b { "true" } else { "false" };
        if let Some(new) = land.blocks().alter(id, &[("has_bottle_0", word(has[0])), ("has_bottle_1", word(has[1])), ("has_bottle_2", word(has[2]))]).filter(|&n| n != id) {
            self.set(land, p, new);
        }
    }

    // Beacons.

    /// `BeaconBlockEntity.updateBase`: how many steps its pyramid has.
    pub fn pyramid(&self, land: &dyn Land, p: [i32; 3]) -> u8 {
        let base = |b: &str| matches!(b, "iron_block" | "gold_block" | "diamond_block" | "emerald_block" | "netherite_block");
        let step = |n: i32| (-n..=n).all(|x| (-n..=n).all(|z| land.info(p[0] + x, p[1] - n, p[2] + z).is_some_and(|i| base(i.block))));
        // Nothing opaque may stand over it.
        let open = land.top(p[0], p[2]).is_none_or(|t| (p[1] + 1..t).all(|y| land.info(p[0], y, p[2]).is_none_or(|i| !i.opaque || i.block == "bedrock")));
        if open { (1..=4).take_while(|&n| step(n)).count() as u8 } else { 0 }
    }
    /// `BeaconBlockEntity.applyEffects`.
    fn shine(&mut self, land: &dyn Land, p: [i32; 3], [first, second]: [u8; 2]) {
        let n = self.pyramid(land, p);
        if n == 0 || land.info(p[0], p[1], p[2]).is_none_or(|i| i.block != "beacon") {
            return;
        }
        self.say("block.beacon.ambient", middle(p), 1.0, 1.0);
        let reach = n as f64 * 10.0 + 10.0;
        let me = self.player.pos;
        if (me[0] - p[0] as f64 - 0.5).abs() > reach || (me[2] - p[2] as f64 - 0.5).abs() > reach || me[1] < p[1] as f64 - reach {
            return;
        }
        let ticks = (9 + n as i32 * 2) * 20;
        let strong = n >= 4 && first == second;
        self.feel(Effect::new(first - 1, ticks, strong as u8), 1.0);
        if n >= 4 && second > 0 && second != first {
            self.feel(Effect::new(second - 1, ticks, 0), 1.0);
        }
    }

    // What the windows of the tables ask of the world.

    /// The shelves round an enchanting table that count (`EnchantingTableBlock.BOOKSHELF_OFFSETS`).
    pub(super) fn shelves(&self, land: &dyn Land, p: [i32; 3]) -> i32 {
        let mut n = 0;
        for (x, y, z) in (-2..=2i32).flat_map(|x| (0..=1).flat_map(move |y| (-2..=2i32).map(move |z| (x, y, z)))) {
            if x.abs() != 2 && z.abs() != 2 {
                continue;
            }
            let free = land.info(p[0] + x / 2, p[1] + y, p[2] + z / 2).is_some_and(|i| i.boxes.is_empty() || i.gives_way);
            n += (free && land.info(p[0] + x, p[1] + y, p[2] + z).is_some_and(|i| i.block == "bookshelf")) as i32;
        }
        n
    }
    /// `EnchantmentMenu.slotsChanged` and the results of the other tables, after every press.
    pub(super) fn reckon(&mut self, land: &dyn Land) {
        let Some(mut w) = self.window.take() else { return };
        if let Screen::Mount(id, _) = w.kind {
            // What was put on it or taken off shows at once.
            let on = self.stores.get(&Self::pack_of(id)).map(|s| (s.items[0], s.items[1]));
            let me = self.player.pos;
            let near = if let (Some(m), Some((saddle, gear))) = (self.mobs.iter_mut().find(|m| m.id == id && m.alive()), on) {
                let new = m.saddle.empty() && !saddle.empty();
                (m.saddle, m.gear) = (saddle, gear);
                let at = m.at;
                if new {
                    self.say("entity.horse.saddle", at, 0.5, 1.0);
                }
                distance2(at, me) < 64.0
            } else {
                false
            };
            self.window = Some(w);
            if !near {
                self.shut();
            }
            return;
        }
        if std::mem::take(&mut w.names) {
            self.ask = Some((Ask::Name, w.title.clone()));
        }
        if let Some(i) = w.wish.take() {
            let (kind, powers) = (w.kind, w.powers);
            self.window = Some(w);
            match kind {
                Screen::Bench(_, Bench::Enchant) => self.take_offer(land.blocks(), i),
                Screen::Bench(_, Bench::Beacon) => self.bless(powers),
                _ => {}
            }
            return;
        }
        if !std::mem::take(&mut w.stale) {
            self.window = Some(w);
            return;
        }
        if let Screen::Bench(p, bench) = w.kind {
            let blocks = land.blocks();
            let g = w.grid;
            (w.cost, w.used) = (0, 0);
            match bench {
                Bench::Anvil => {
                    if g[0] != w.first {
                        w.title = g[0].more.get().name.clone();
                        w.first = g[0];
                    }
                    let made = special::anvil(&g[0], &g[1], &w.title, !self.survival, blocks);
                    (w.made, w.cost, w.used) = made.unwrap_or_default();
                    w.poor = self.survival && w.cost > self.levels.level;
                }
                Bench::Grind => {
                    let made = special::grind(&g[0], &g[1], blocks);
                    (w.made, w.cost) = made.unwrap_or_default();
                }
                Bench::Smith => w.made = special::forge(&g, blocks).unwrap_or_default(),
                Bench::Loom => {
                    let all = special::weaves(&g);
                    if all != w.weaves {
                        w.chosen = (all.len() == 1).then_some(0);
                        (w.weaves, w.top) = (all, 0);
                    }
                    w.made = w.chosen.and_then(|i| w.weaves.get(i)).and_then(|&k| special::weave(&g, k, blocks)).unwrap_or_default();
                }
                Bench::Chart => {
                    let m = self.map_of(&g[0]).and_then(|id| self.maps.get(&id));
                    w.made = m.and_then(|m| special::chart(&g, blocks, m.scale, m.locked)).unwrap_or_default();
                }
                Bench::Enchant => {
                    let item = g[0];
                    let name = if item.empty() { String::new() } else { items::name(blocks, item.item) };
                    let fresh = !item.empty() && item.more.get().enchants.is_empty() && items::named(&name).is_some_and(|i| i.enchantable > 0);
                    w.prices = [0; 3];
                    w.clues = [None; 3];
                    if fresh {
                        let shelves = self.shelves(land, p);
                        let mut r = Random::new(self.enchanting);
                        for i in 0..3 {
                            let c = enchant::price(i, shelves, &name, &mut r);
                            w.prices[i as usize] = if c < i + 1 { 0 } else { c };
                        }
                        for i in 0..3 {
                            if w.prices[i] > 0 {
                                let l = self.lots(&name, i, w.prices[i]);
                                let mut r = Random::new(self.enchanting ^ 77 ^ i as u64);
                                w.clues[i] = (!l.is_empty()).then(|| l[r.int(l.len() as i32) as usize]);
                            }
                        }
                    }
                }
                Bench::Beacon => {}
            }
        }
        self.window = Some(w);
    }
    /// `EnchantmentMenu.getEnchantmentList`.
    fn lots(&self, name: &str, place: usize, cost: i32) -> Vec<(u8, u8)> {
        let mut r = Random::new(self.enchanting.wrapping_add(place as u64));
        let mut l = enchant::choose(name, cost, &enchant::tabled(), &mut r);
        if name == "book" && l.len() > 1 {
            let i = r.int(l.len() as i32) as usize;
            l.remove(i);
        }
        l
    }
    /// One of the three offers of an enchanting table is taken.
    pub fn take_offer(&mut self, blocks: &Blocks, place: usize) {
        let Some(w) = &self.window else { return };
        let Screen::Bench(p, Bench::Enchant) = w.kind else { return };
        let (cost, item, lapis) = (w.prices[place], w.grid[0], w.grid[1].count as i32);
        let need = place as i32 + 1;
        if cost == 0 || item.empty() || self.survival && (lapis < need || self.levels.level < cost.max(need)) {
            return;
        }
        let name = items::name(blocks, item.item);
        let l = self.lots(&name, place, cost);
        if l.is_empty() {
            return;
        }
        let mut new = item;
        if name == "book" && let Some(t) = Thing::named("enchanted_book") {
            new.item = t.id();
        }
        let new = new.with(|e| l.iter().for_each(|x| e.enchant(x.0, x.1)));
        if self.survival {
            self.levels.level -= need;
        }
        self.enchanting = self.random.int(i32::MAX) as u64;
        let survival = self.survival;
        if let Some(w) = &mut self.window {
            w.grid[0] = new;
            if survival {
                w.grid[1].take(need as u8);
            }
            w.stale = true;
        }
        self.say("block.enchantment_table.use", middle(p), 1.0, 1.0);
    }
    /// What came out of a table was taken: what that costs, and what is heard.
    pub(super) fn settle_bench(&mut self, land: &mut dyn Land) {
        let Some(w) = &mut self.window else { return };
        let taken = std::mem::take(&mut w.taken);
        let Screen::Bench(p, bench) = w.kind else { return };
        if taken.empty() {
            return;
        }
        let cost = w.paid;
        let at = middle(p);
        match bench {
            Bench::Anvil => {
                if self.survival {
                    self.levels.level = (self.levels.level - cost).max(0);
                }
                let id = land.block(p[0], p[1], p[2]).unwrap_or(0);
                let block = land.blocks().get(id).block;
                if self.survival && self.random.float() < 0.12 {
                    let next = match block { "anvil" => "chipped_anvil", "chipped_anvil" => "damaged_anvil", _ => "" };
                    if next.is_empty() {
                        self.set(land, p, 0);
                        self.signal(land, 1029, p, 0);
                        self.shut();
                    } else {
                        if let Some(new) = land.blocks().like(id, next) {
                            self.set(land, p, new);
                        }
                        self.signal(land, 1030, p, 0);
                    }
                } else {
                    self.signal(land, 1030, p, 0);
                }
            }
            Bench::Grind => {
                let half = (cost + 1) / 2;
                if cost > 0 {
                    let worth = half + self.random.int(half);
                    self.reward(worth, at);
                }
                self.say("block.grindstone.use", at, 1.0, 1.0);
            }
            Bench::Smith => self.say("block.smithing_table.use", at, 1.0, 1.0),
            Bench::Loom => self.say("ui.loom.take_result", at, 1.0, 1.0),
            Bench::Chart => self.say("ui.cartography_table.take_result", at, 1.0, 1.0),
            _ => {}
        }
    }
    /// Looks for such among what the player has.
    pub(super) fn redraw_all(&mut self) {
        for i in 0..items::SLOTS {
            let s = self.inventory.slots[i];
            if s.name() == "filled_map" {
                self.inventory.slots[i] = self.redraw(s);
            }
        }
        if let Some(s) = self.window.as_ref().map(|w| w.carried).filter(|s| s.name() == "filled_map") {
            let new = self.redraw(s);
            if let Some(w) = &mut self.window {
                w.carried = new;
            }
        }
    }
    /// A map that was made wider or for good by some recipe becomes one of its own.
    pub(super) fn redraw(&mut self, s: Stack) -> Stack {
        let e = s.more.get();
        let (Some(id), what @ 1..=2) = (self.map_of(&s), e.kept[0]) else { return s };
        let Some(m) = self.maps.get(&id).cloned() else { return s };
        let new = if what == 2 {
            let id = self.maps.keys().last().map_or(0, |k| k + 1);
            self.maps.insert(id, maps::Map { locked: true, ..m });
            id
        } else {
            self.new_map([m.center[0] as f64, m.center[1] as f64], (m.scale + 1).min(4))
        };
        s.with(|e| (e.map, e.kept[0]) = (new + 1, 0))
    }
    /// What a beacon is told to do, for an ingot.
    pub fn bless(&mut self, powers: [u8; 2]) {
        let Some(w) = &mut self.window else { return };
        let Screen::Bench(p, Bench::Beacon) = w.kind else { return };
        if w.grid[0].empty() && self.survival || w.level == 0 || powers[0] == 0 {
            return;
        }
        w.grid[0].take(1);
        w.powers = powers;
        self.fitting(p).powers = powers;
        self.say("block.beacon.power_select", middle(p), 1.0, 1.0);
        self.shut();
    }

    // Laying them down and taking them up.

    /// What the item of a block had goes into the block.
    pub(super) fn settle_in(&mut self, land: &dyn Land, p: [i32; 3], name: &str, s: &Stack) {
        let e = s.more.get();
        if name.ends_with("shulker_box") && !e.inside.is_empty() {
            let mut store = Store::new(false, 27);
            for (i, s) in &e.inside {
                if let Some(to) = store.items.get_mut(*i as usize) {
                    *to = *s;
                }
            }
            self.stores.insert(p, store);
        }
        if matches!(name, "beehive" | "bee_nest") {
            self.hives.insert(p, Hive { bees: e.kept[0], honey: e.kept[1], wait: 200 });
        }
        if sign(name) {
            // `SignItem`: it is written on at once.
            let side = land.block(p[0], p[1], p[2]).map_or(0, |id| self.side_of(land, p, id));
            self.fittings.insert(p, Fitting::default());
            self.ask = Some((Ask::Sign(p, side), String::new()));
        } else if name.ends_with("_banner") || name == "decorated_pot" {
            let more = More::of(Extra { layers: e.layers.clone(), sherds: e.sherds, name: e.name.clone(), ..Default::default() });
            if !more.none() || name == "decorated_pot" {
                self.fittings.insert(p, Fitting { more, ..Default::default() });
            }
        }
        if name == "enchanting_table" {
            self.fitting(p);
        }
        if name.ends_with("lightning_rod") {
            self.rods.insert(p);
        }
    }
    /// A block of this kind is gone: what was in it falls out, except what goes with its item.
    pub(super) fn clear_out(&mut self, p: [i32; 3], block: &str) {
        if let Some(f) = self.fittings.remove(&p) {
            if !f.item.empty() {
                self.drop(f.item, middle(p));
                if block == "jukebox" {
                    self.sounds.push(Heard { sound: Sound::Hush, at: middle(p), volume: 0.0, pitch: 1.0 });
                }
            }
            self.gone = Some((p, f));
        }
        self.rods.remove(&p);
    }
    /// The things a block leaves get what only that block had: layers, sherds, what is in a box, bees.
    pub(super) fn endow(&mut self, p: [i32; 3], s: Stack, name: &str) -> Vec<Stack> {
        let f = self.gone.as_ref().filter(|g| g.0 == p).map(|g| g.1.clone());
        if name.ends_with("shulker_box") {
            let inside = self.boxed.take().filter(|b| b.0 == p).map_or_else(Vec::new, |b| b.1);
            return vec![s.with(|e| e.inside = inside)];
        }
        if name.ends_with("_banner") && let Some(f) = f {
            return vec![Stack { more: f.more, ..s }];
        }
        if name == "decorated_pot" && let Some(f) = f {
            return vec![Stack { more: f.more, ..s }];
        }
        if matches!(name, "beehive" | "bee_nest") && let Some(h) = self.unhived.take().filter(|h| h.0 == p) {
            return vec![s.with(|e| e.kept = h.1)];
        }
        vec![s]
    }
    /// The four sides of a pot that was smashed (`DecoratedPotBlock.getDrops`, `dynamic` sherds).
    pub(super) fn shards(&self, p: [i32; 3], blocks: &Blocks) -> Vec<Stack> {
        let sides = self.gone.as_ref().filter(|g| g.0 == p).map_or([0; 4], |g| g.1.more.get().sherds);
        let list = &wares::lists().sherds;
        let name = |s: u8| if s == 0 { "brick" } else { list.get(s as usize - 1).map_or("brick", String::as_str) };
        sides.iter().filter_map(|&s| items::by_name(blocks, name(s))).map(|i| Stack::new(i, 1)).collect()
    }

    pub(super) fn fitting_lines(&self, blocks: &Blocks) -> String {
        let hide = |s: &str| crate::extra::text(blocks, More::of(Extra { name: s.into(), ..Default::default() }));
        let mut o = String::new();
        for (p, f) in &self.fittings {
            let more = crate::extra::text(blocks, f.more);
            let item = if f.item.empty() { "-".into() } else { crate::extra::write(blocks, &f.item) };
            o += &format!("fitting {} {} {} {} {item} {} {} {} {} {}", p[0], p[1], p[2], if more.is_empty() { "-" } else { &more }, f.page, f.ticks, f.powers[0], f.powers[1], f.waxed as u8);
            o += &format!(" {} {} {} {}", f.ink[0], f.ink[1], f.glow[0] as u8, f.glow[1] as u8);
            for l in f.text.iter().flatten() {
                o += &format!(" {}", if l.is_empty() { "-".into() } else { hide(l) });
            }
            o.push('\n');
        }
        o
    }
    pub(super) fn take_fitting(&mut self, blocks: &Blocks, w: &[&str]) -> Option<()> {
        let n = |i: usize| w.get(i).and_then(|v| v.parse::<i32>().ok());
        let show = |s: &str| if s == "-" { String::new() } else { crate::extra::parse(blocks, s).get().name.clone() };
        let mut f = Fitting { more: crate::extra::parse(blocks, w.get(3)?), item: crate::extra::read(blocks, w.get(4)?).unwrap_or_default(), page: n(5)? as u16, ticks: n(6)?, powers: [n(7)? as u8, n(8)? as u8], waxed: n(9)? != 0, ..Default::default() };
        f.ink = [n(10)? as u8 % 16, n(11)? as u8 % 16];
        f.glow = [n(12)? != 0, n(13)? != 0];
        for (i, l) in f.text.iter_mut().flatten().enumerate() {
            *l = w.get(14 + i).map_or_else(String::new, |s| show(s));
        }
        self.fittings.insert([n(0)?, n(1)?, n(2)?], f);
        Some(())
    }
    /// The colour a sign's side is written in.
    pub fn ink(f: &Fitting, side: usize) -> u32 {
        let c = [0xffffff, 0xff681f, 0xff00ff, 0x9ac0cd, 0xffff00, 0xbfff00, 0xff69b4, 0x808080, 0xd3d3d3, 0x00ffff, 0xa020f0, 0x0000ff, 0x8b4513, 0x00ff00, 0xff0000, 0x000000][f.ink[side] as usize % COLORS.len()];
        if f.glow[side] { c } else { [16, 8, 0].iter().fold(0, |o, s| o << 8 | ((c >> s & 255) as f32 * 0.4) as u32) }
    }
}
