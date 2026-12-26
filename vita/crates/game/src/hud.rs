//! What lies over the world: the bar, hearts, the bag, the menu and the numbers.
use crate::app::{App, Entry, HINT, MENU, SCENES, Screen};
use crate::platform::Pad;
use crate::render::{HEIGHT, Renderer, Sheet, Stats, WIDTH};
use horizon_vita_core::art::{self, Picture};
use horizon_vita_core::blocks::Blocks;
use horizon_vita_core::items::{self, BAR, SLOTS, Stack, Thing};
use horizon_vita_core::font;
use horizon_vita_core::mesh::Models;
use horizon_vita_core::pack::pack;
use horizon_vita_core::sim::{AIR, Sim};

pub const WHITE: [u8; 4] = [255, 255, 255, 255];
pub const YELLOW: [u8; 4] = [255, 214, 90, 255];
const GREY: [u8; 4] = [180, 184, 192, 255];
const SHADE: [u8; 4] = [0, 0, 0, 130];
const PANEL: [u8; 4] = [16, 18, 26, 225];
const SLOT: f32 = 48.0;
/// The game's own overlay pictures are drawn three pixels to one.
const PIXEL: f32 = 3.0;

/// Where the bar's first slot is, and how wide each is.
fn bar() -> (f32, f32, f32) {
    let (slot, low) = if pack().is_some() { (20.0 * PIXEL, PIXEL) } else { (SLOT, 6.0) };
    ((WIDTH as f32 - slot * BAR as f32) / 2.0, HEIGHT as f32 - slot - low, slot)
}
/// The bar's slot under a finger.
pub fn bar_slot([x, y]: [f32; 2]) -> Option<usize> {
    let (left, top, slot) = bar();
    (y >= top - 8.0 && (left..left + slot * BAR as f32).contains(&x)).then(|| ((x - left) / slot) as usize)
}
fn width(text: &str, scale: f32) -> f32 {
    text.chars().map(|c| font::letter(c).1).sum::<f32>() * scale
}

/// The open bag: in creative mode every item there is, in survival what one has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bag {
    at: usize,
    scroll: usize,
    /// In survival: what the pointer carries.
    carried: Stack,
    /// Until a held button steps again.
    again: f32,
}
const COLUMNS: usize = 12;
const ROWS: usize = 7;
impl Bag {
    fn grid(survival: bool) -> (usize, f32, f32) {
        let columns = if survival { BAR } else { COLUMNS };
        (columns, (WIDTH as f32 - columns as f32 * SLOT) / 2.0, if survival { 150.0 } else { 76.0 })
    }
    fn catalog(blocks: &Blocks) -> Vec<u16> {
        Thing::all().map(Thing::id).chain(blocks.items.iter().copied()).collect()
    }
    /// Returns whether it stays open.
    pub fn buttons(&mut self, pad: &Pad, was: &Pad, dt: f32, sim: &mut Sim, blocks: &Blocks) -> bool {
        let hit = |f: fn(&Pad) -> bool| f(pad) && !f(was);
        let survival = sim.survival;
        let (columns, left, top) = Self::grid(survival);
        let list = Self::catalog(blocks);
        let count = if survival { SLOTS } else { list.len() };
        // The stick moves the pointer too, as far as it is pushed.
        self.again -= dt;
        let way = |p: &Pad| [(p.right || p.walk[0] > 0.6) as i32 - (p.left || p.walk[0] < -0.6) as i32, (p.down || p.walk[1] > 0.6) as i32 - (p.up || p.walk[1] < -0.6) as i32];
        let (now, before) = (way(pad), way(was));
        if now != [0, 0] && (now != before || self.again <= 0.0) {
            self.again = if now != before { 0.32 } else { 0.09 };
            let (x, y) = ((self.at % columns) as i32 + now[0], (self.at / columns) as i32 + now[1]);
            let rows = count.div_ceil(columns) as i32;
            self.at = ((y.rem_euclid(rows) * columns as i32 + x.rem_euclid(columns as i32)) as usize).min(count - 1);
        }
        let mut press = hit(|p| p.cross);
        if let (Some([x, y]), None) = (pad.touch, was.touch) {
            if !survival && let Some(slot) = bar_slot([x, y]) {
                sim.inventory.held = slot;
            } else if x >= left && y >= top && x < left + columns as f32 * SLOT {
                let i = ((y - top) / SLOT) as usize * columns + ((x - left) / SLOT) as usize + self.scroll * columns;
                if i < count && (survival || y < top + ROWS as f32 * SLOT) {
                    (self.at, press) = (i, true);
                }
            }
        }
        let row = self.at / columns;
        self.scroll = self.scroll.clamp((row + 1).saturating_sub(ROWS), row);
        if survival {
            if press {
                // The bar is drawn last, under the rows it goes with.
                let s = &mut sim.inventory.slots[slot_at(self.at)];
                if !s.empty() && s.item == self.carried.item && !self.carried.empty() && Thing::of(s.item).is_none_or(|t| t.most() > 1) {
                    let n = self.carried.count.min(64 - s.count);
                    s.count += n;
                    self.carried.count -= n;
                } else {
                    std::mem::swap(s, &mut self.carried);
                }
            }
        } else {
            if press {
                // Into the hand itself, so that the bar is laid out as one likes.
                let item = list[self.at];
                let most = Thing::of(item).map_or(64, Thing::most);
                sim.inventory.slots[sim.inventory.held] = Stack::new(item, most);
            }
            if hit(|p| p.square) {
                sim.inventory.slots[sim.inventory.held] = Stack::default();
            }
            if hit(|p| p.r) {
                sim.inventory.held = (sim.inventory.held + 1) % BAR;
            }
            if hit(|p| p.l) {
                sim.inventory.held = (sim.inventory.held + BAR - 1) % BAR;
            }
        }
        if hit(|p| p.circle) || hit(|p| p.triangle) || hit(|p| p.start) {
            if !self.carried.empty() {
                let left = sim.inventory.add(self.carried.item, self.carried.count);
                if left > 0 {
                    let at = sim.eye();
                    sim.drop(Stack::new(self.carried.item, left), at);
                }
            }
            return false;
        }
        true
    }
    fn draw(&self, r: &mut Renderer, sim: &Sim, blocks: &Blocks, models: &Models) {
        let (columns, left, top) = Self::grid(sim.survival);
        let list = Self::catalog(blocks);
        let rows = if sim.survival { 4 } else { ROWS };
        r.rect(left - 14.0, top - 44.0, columns as f32 * SLOT + 28.0, rows as f32 * SLOT + 92.0, PANEL);
        let count = if sim.survival { SLOTS } else { list.len() };
        let stack = |i: usize| if sim.survival { sim.inventory.slots[slot_at(i)] } else { Stack::new(list[i], 1) };
        let title = if stack(self.at).empty() { String::new() } else { title(blocks, stack(self.at).item) };
        r.text(left, top - 32.0, 2.0, if sim.survival { "Inventory" } else { "All items" }, YELLOW);
        r.text(left + columns as f32 * SLOT - width(&title, 2.0), top - 32.0, 2.0, &title, WHITE);
        for i in self.scroll * columns..count.min((self.scroll + rows) * columns) {
            let (x, y) = (left + (i % columns) as f32 * SLOT, top + (i / columns - self.scroll) as f32 * SLOT);
            // The bar's own row stands apart.
            let y = if sim.survival && i / columns == 3 { y + 8.0 } else { y };
            slot(r, x, y, stack(i), i == self.at, blocks, models);
            if i == self.at && !self.carried.empty() {
                item(r, x + 14.0, y - 10.0, 38.0, self.carried, blocks, models);
            }
        }
        let hint = if sim.survival { "X take or put   Circle close" } else { "X to hand   L / R slot   Square empty   Circle close" };
        r.text(left, top + rows as f32 * SLOT + 22.0, 1.5, hint, GREY);
    }
}
/// The bag shows its rows first and the bar last; the slots are kept the other way round.
fn slot_at(i: usize) -> usize {
    (i + BAR) % SLOTS
}

fn title(blocks: &Blocks, item: u16) -> String {
    let name = match (Thing::of(item), pack()) {
        (Some(t), Some(p)) => p.items[(t.id() - items::THINGS) as usize].0.clone(),
        _ => items::name(blocks, item),
    };
    let words = name.split('_').map(|w| w[..w.len().min(1)].to_uppercase() + w.get(1..).unwrap_or(""));
    words.collect::<Vec<_>>().join(" ")
}

fn slot(r: &mut Renderer, x: f32, y: f32, s: Stack, on: bool, blocks: &Blocks, models: &Models) {
    if on {
        r.rect(x, y, SLOT, SLOT, WHITE);
    }
    r.rect(x + 2.0, y + 2.0, SLOT - 4.0, SLOT - 4.0, if on { [74, 80, 100, 255] } else { [12, 14, 20, 150] });
    // Two pixels to one of a picture's sixteen.
    item(r, x + 8.0, y + 8.0, SLOT - 16.0, s, blocks, models);
}
fn item(r: &mut Renderer, x: f32, y: f32, size: f32, s: Stack, blocks: &Blocks, models: &Models) {
    if s.empty() {
        return;
    }
    let flat = match Thing::of(s.item) {
        Some(t) => Some(art::icon(t)),
        None => art::flat(&blocks.get(s.item).block),
    };
    match flat {
        Some(p) => r.picture(x, y, size, size, p),
        None => block(r, x, y, size, s.item, blocks, models),
    }
    if s.count > 1 {
        let n = s.count.to_string();
        // Beyond the picture by a pixel to the right, as the game has it.
        let k = if size > 40.0 { 3.0 } else { 2.0 };
        let (x, y) = (x + size + k - width(&n, k), y + size - 7.0 * k);
        r.text(x + k, y + k, k, &n, [62, 62, 62, 255]);
        r.text(x, y, k, &n, WHITE);
    }
}
/// A block seen from above one corner; plants and torches flat.
fn block(r: &mut Renderer, x: f32, y: f32, size: f32, id: u16, blocks: &Blocks, models: &Models) {
    const TINTS: [[f32; 3]; 4] = [[1.0; 3], [0.49, 0.74, 0.4], [0.36, 0.66, 0.26], [0.25, 0.46, 0.89]];
    let state = &models.states[id as usize];
    let uv = |tile: u16, uv: [u8; 2]| models.uv(tile, uv).map(|v| v as f32 / 65535.0);
    let color = |t: u8, k: f32| {
        let c = TINTS[t as usize].map(|v| (v * k * 255.0) as u8);
        [c[0], c[1], c[2], 255]
    };
    if blocks.get(id).boxes.is_empty() {
        if let Some(q) = state.quads.get(2) {
            let c = |a: u8, b: u8| ([x + a as f32 / 128.0 * size, y + b as f32 / 128.0 * size], uv(q.tile, [a, b]));
            r.quad(Sheet::Atlas, [c(0, 0), c(0, 128), c(128, 128), c(128, 0)], color(q.tint, 1.0));
        }
        return;
    }
    let mut seen: Vec<_> = state.quads.iter().filter(|q| matches!(q.dir, 1 | 3 | 5)).collect();
    seen.sort_by_key(|q| q.pos.iter().flatten().map(|&v| v as i32).sum::<i32>());
    for q in seen {
        let shade = [0.0, 1.0, 0.0, 0.78, 0.0, 0.58][q.dir as usize];
        let corners = std::array::from_fn(|i| {
            let [a, b, c] = q.pos[i].map(|v| v as f32 / 32.0);
            let at = [x + size * (0.5 + (a - c) * 0.46), y + size * (0.5 + (a + c - 1.0) * 0.23 - (b - 0.5) * 0.54)];
            (at, uv(q.tile, q.uv[i]))
        });
        r.quad(Sheet::Atlas, corners, color(q.tint, shade));
    }
}

pub fn loading(r: &mut Renderer, part: f32) {
    r.clear();
    r.text(330.0, 220.0, 4.0, "Horizon Vita", WHITE);
    r.rect(330.0, 280.0, 300.0, 10.0, [255, 255, 255, 50]);
    r.rect(330.0, 280.0, 300.0 * part, 10.0, YELLOW);
    r.text(330.0, 300.0, 2.0, "Loading terrain", WHITE);
    r.overlay();
}

fn middle(r: &mut Renderer, y: f32, scale: f32, text: &str, color: [u8; 4]) {
    let x = (WIDTH as f32 - width(text, scale)) / 2.0;
    r.text(x + scale, y + scale, scale, text, [0, 0, 0, color[3] / 2]);
    r.text(x, y, scale, text, color);
}

pub fn draw(app: &mut App, s: &Stats) {
    let (sim, blocks, models) = (&app.sim, &app.blocks, &app.models);
    let r = &mut app.render;
    if app.numbers {
        let (frame, cpu) = app.meter.means();
        let p = sim.player.pos;
        r.rect(8.0, 8.0, 408.0, 88.0, SHADE);
        r.text(16.0, 14.0, 2.0, &format!("{:.0} FPS  {:.1} ms  CPU {:.1}", 1.0 / frame.max(1e-4), frame * 1000.0, cpu * 1000.0), YELLOW);
        r.text(16.0, 34.0, 2.0, &format!("{} Chunks  {} draws  {} tri", app.radius, s.draws, s.quads * 2), WHITE);
        r.text(16.0, 54.0, 2.0, &format!("{:.0} {:.0} {:.0}  {} Mobs", p[0].floor(), p[1].floor(), p[2].floor(), sim.mobs.len()), WHITE);
        r.text(16.0, 74.0, 2.0, &format!("{:02}:{:02}{}", (sim.time / 1000 + 6) % 24, sim.time % 1000 * 60 / 1000, if sim.player.flying { "  Flying" } else { "" }), WHITE);
    }
    if let Some(b) = &app.bench {
        r.text(16.0, 510.0, 2.0, &format!("Benchmark {}/{}: {}  Circle stops", b.scene + 1, SCENES.len(), SCENES[b.scene]), YELLOW);
        r.overlay();
        return;
    }
    if sim.hurt > 6 && sim.survival {
        r.rect(0.0, 0.0, WIDTH as f32, HEIGHT as f32, [200, 20, 20, 60]);
    }
    let (cx, cy) = (WIDTH as f32 / 2.0, HEIGHT as f32 / 2.0);
    if app.screen == Screen::Play && !sim.dead() && pack().is_some() {
        r.picture(cx - 15.0, cy - 15.0, 30.0, 30.0, art::picture(Picture::Crosshair));
    } else if app.screen == Screen::Play && !sim.dead() {
        for (w, h, c) in [(20.0, 4.0, [0, 0, 0, 90]), (4.0, 20.0, [0, 0, 0, 90]), (18.0, 2.0, [255, 255, 255, 220]), (2.0, 18.0, [255, 255, 255, 220])] {
            r.rect(cx - w / 2.0, cy - h / 2.0, w, h, c);
        }
    }
    if !matches!(app.screen, Screen::Menu(_) | Screen::Help | Screen::Report) {
        let (left, top, wide) = bar();
        let own = pack().is_none();
        if own {
            for i in 0..BAR {
                slot(r, left + i as f32 * SLOT, top, sim.inventory.slots[i], i == sim.inventory.held, blocks, models);
            }
        } else {
            r.picture(left - PIXEL, top - PIXEL, 182.0 * PIXEL, 22.0 * PIXEL, art::picture(Picture::Bar));
            r.picture(left - 2.0 * PIXEL + sim.inventory.held as f32 * wide, top - 2.0 * PIXEL, 24.0 * PIXEL, 23.0 * PIXEL, art::picture(Picture::Chosen));
            for (i, s) in sim.inventory.slots[..BAR].iter().enumerate() {
                item(r, left + i as f32 * wide + 2.0 * PIXEL, top + 2.0 * PIXEL, 16.0 * PIXEL, *s, blocks, models);
            }
        }
        let (size, step) = if own { (20.0, 19.0) } else { (9.0 * PIXEL, 8.0 * PIXEL) };
        let row = top - size - 5.0;
        if sim.survival {
            for i in 0..10 {
                let have = sim.health.ceil() - i as f32 * 2.0;
                let x = left + i as f32 * step;
                r.picture(x, row, size, size, art::picture(Picture::NoHeart));
                if have >= 1.0 {
                    r.picture(x, row, size, size, art::picture(if have >= 2.0 { Picture::Heart } else { Picture::HalfHeart }));
                }
            }
            if sim.air < AIR {
                for i in 0..(sim.air.max(0) * 10 + AIR - 1) / AIR {
                    let x = left + wide * BAR as f32 - size - i as f32 * step;
                    if own {
                        r.rect(x + 2.0, row + 4.0, 13.0, 13.0, [90, 160, 240, 255]);
                        r.rect(x + 5.0, row + 7.0, 4.0, 4.0, WHITE);
                    } else {
                        r.picture(x, row, size, size, art::picture(Picture::Air));
                    }
                }
            }
        }
        if app.named > 0.0 && app.screen == Screen::Play && !sim.inventory.hand().empty() {
            let a = (app.named * 255.0).min(255.0) as u8;
            middle(r, row - 26.0, 2.0, &title(blocks, sim.inventory.hand().item), [255, 255, 255, a]);
        }
    }
    match &app.screen {
        Screen::Play if sim.dead() => {
            r.rect(0.0, 0.0, WIDTH as f32, HEIGHT as f32, [110, 0, 0, 120]);
            middle(r, 200.0, 6.0, "You died", WHITE);
            middle(r, 280.0, 2.5, "X return to the start", YELLOW);
        }
        Screen::Play => {
            if app.hint > 0.0 {
                middle(r, 40.0, 2.0, HINT.0, HINT.1);
            }
        }
        Screen::Bag(bag) => bag.draw(r, sim, blocks, models),
        Screen::Menu(at) => {
            r.rect(0.0, 0.0, WIDTH as f32, HEIGHT as f32, [0, 0, 0, 110]);
            r.rect(230.0, 56.0, 500.0, 432.0, PANEL);
            r.text(256.0, 74.0, 3.0, "Horizon Vita", YELLOW);
            r.text(620.0, 82.0, 1.5, concat!("V", env!("CARGO_PKG_VERSION")), GREY);
            let on = |b: bool| if b { "On" } else { "Off" }.to_string();
            for (i, e) in MENU.iter().enumerate() {
                let y = 118.0 + i as f32 * 33.0;
                if i == *at {
                    r.rect(244.0, y - 7.0, 472.0, 31.0, [80, 88, 116, 255]);
                }
                let (name, value) = match e {
                    Entry::Resume => ("Back to the game", String::new()),
                    Entry::Mode => ("Game mode", if sim.survival { "Survival" } else { "Creative" }.into()),
                    Entry::Distance => ("Render distance", format!("{} chunks", app.radius)),
                    Entry::Hour => ("Time of day", format!("{:02}:00", (sim.time / 1000 + 6) % 24)),
                    Entry::Clock => ("Day and night pass", on(sim.clock_runs)),
                    Entry::Wild => ("Mobs appear", on(sim.wild)),
                    Entry::Volume => ("Sound", if app.volume == 0 { "Off".into() } else { format!("{}", app.volume) }),
                    Entry::Numbers => ("Show FPS", on(app.numbers)),
                    Entry::Help => ("Controls", String::new()),
                    Entry::Bench => ("Benchmark, 1 minute", String::new()),
                };
                r.text(256.0, y, 2.0, name, WHITE);
                r.text(700.0 - width(&value, 2.0), y, 2.0, &value, YELLOW);
            }
            match &app.stream.trouble {
                Some(e) => r.text(256.0, 462.0, 1.5, &format!("Not saved: {}", e.chars().take(38).collect::<String>()), [255, 110, 100, 255]),
                None => r.text(256.0, 462.0, 1.5, "The game saves by itself.   Left / right change", GREY),
            }
        }
        Screen::Help => {
            const LINES: [(&str, &str); 14] = [
                ("Left stick", "Walk, twice forward to run"),
                ("Right stick", "Look"),
                ("R", "Break, hit"),
                ("L", "Place, use, feed, eat"),
                ("X", "Jump, twice to fly (creative)"),
                ("Circle", "Sneak, fly down"),
                ("Triangle", "Items"),
                ("Square", "Take the block looked at (creative)"),
                ("Left / right", "Choose from the bar, or touch it"),
                ("Up", "Run on or off"),
                ("Start", "Menu"),
                ("Select", "FPS and other numbers"),
                ("", ""),
                ("", "Wheat: cows, sheep   Carrot: pigs   Seeds: chickens"),
            ];
            r.rect(110.0, 60.0, 740.0, 424.0, PANEL);
            r.text(140.0, 78.0, 3.0, "Controls", YELLOW);
            for (i, (a, b)) in LINES.iter().enumerate() {
                let y = 122.0 + i as f32 * 24.0;
                r.text(140.0, y, 2.0, a, YELLOW);
                r.text(if a.is_empty() { 140.0 } else { 320.0 }, y, if a.is_empty() { 1.75 } else { 2.0 }, b, WHITE);
            }
            r.text(140.0, 462.0, 1.5, "Circle closes", GREY);
        }
        Screen::Report => {
            let h = app.report.len() as f32 * 26.0 + 24.0;
            r.rect(20.0, 160.0, WIDTH as f32 - 40.0, h, [0, 0, 0, 190]);
            for (i, line) in app.report.iter().enumerate() {
                r.text(34.0, 174.0 + i as f32 * 26.0, 1.75, line, if i == 0 { YELLOW } else { WHITE });
            }
        }
    }
    r.overlay();
}
