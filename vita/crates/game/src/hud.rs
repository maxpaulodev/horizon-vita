//! What lies over the world: the bar, hearts, the bag, the menu and the numbers.
use crate::app::{App, Entry, GRAPHICS, HINT, MENU, SCENES, Screen};
use crate::render::{HEIGHT, Renderer, Sheet, Stats, WIDTH};
use horizon_vita_core::art::{self, Picture};
use horizon_vita_core::blocks::Blocks;
use horizon_vita_core::items::{self, BAR, Stack, Thing};
use horizon_vita_core::font;
use horizon_vita_core::mesh::Models;
use horizon_vita_core::pack::{View, Where, pack};
use horizon_vita_core::sim::AIR;

pub const WHITE: [u8; 4] = [255, 255, 255, 255];
pub const YELLOW: [u8; 4] = [255, 214, 90, 255];
pub const GREY: [u8; 4] = [180, 184, 192, 255];
const SHADE: [u8; 4] = [0, 0, 0, 130];
pub const PANEL: [u8; 4] = [16, 18, 26, 225];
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
pub fn width(text: &str, scale: f32) -> f32 {
    text.chars().map(|c| font::letter(c).1).sum::<f32>() * scale
}

pub fn title(blocks: &Blocks, item: u16) -> String {
    spelled(&items::name(blocks, item))
}
/// `iron_ingot` as Iron Ingot.
pub fn spelled(name: &str) -> String {
    let words = name.split('_').map(|w| w[..w.len().min(1)].to_uppercase() + w.get(1..).unwrap_or(""));
    words.collect::<Vec<_>>().join(" ")
}

/// A place of the lists: its ground. What lies in it is drawn by [`item`] after all of them.
pub fn slot(r: &mut Renderer, x: f32, y: f32, on: bool) {
    if on {
        r.rect(x, y, SLOT, SLOT, WHITE);
    }
    r.rect(x + 2.0, y + 2.0, SLOT - 4.0, SLOT - 4.0, if on { [74, 80, 100, 255] } else { [12, 14, 20, 150] });
}
/// Pictures and numbers are held back: the renderer has to `settle` after a row of these.
pub fn item(r: &mut Renderer, x: f32, y: f32, size: f32, s: Stack, blocks: &Blocks, models: &Models) {
    if s.empty() {
        return;
    }
    let flat = match Thing::of(s.item) {
        Some(t) => Some(art::icon(t)),
        None => art::flat(&blocks.get(s.item).block),
    };
    match flat {
        Some(p) => r.picture_late(x, y, size, size, p),
        None => block(r, x, y, size, blocks.shown(s.item), &blocks.get(s.item).block, models),
    }
    let worn = Thing::of(s.item).filter(|t| s.worn > 0 && t.item().lasts > 0);
    if worn.is_none() && s.count < 2 {
        return;
    }
    r.over(|r| {
        // How much is left of a tool, as a bar under it.
        if let Some(t) = worn {
            let left = 1.0 - s.worn as f32 / t.item().lasts as f32;
            let k = size / 16.0;
            r.rect(x + 2.0 * k, y + 13.0 * k, 13.0 * k, 2.0 * k, [0, 0, 0, 255]);
            r.rect(x + 2.0 * k, y + 13.0 * k, (13.0 * left).round() * k, k, [(255.0 * (2.0 - 2.0 * left).min(1.0)) as u8, (255.0 * (2.0 * left).min(1.0)) as u8, 0, 255]);
        }
        if s.count > 1 {
            let n = s.count.to_string();
            // Beyond the picture by a pixel to the right, as the game has it.
            let k = if size > 40.0 { 3.0 } else { 2.0 };
            let (x, y) = (x + size + k - width(&n, k), y + size - 7.0 * k);
            r.text(x + k, y + k, k, &n, [62, 62, 62, 255]);
            r.text(x, y, k, &n, WHITE);
        }
    });
}
/// A block as the game shows it in a slot: its shape turned, seen from the front, lit from the upper left.
fn block(r: &mut Renderer, x: f32, y: f32, size: f32, id: u16, name: &str, models: &Models) {
    const TINTS: [[f32; 3]; 4] = [[1.0; 3], [0.49, 0.74, 0.4], [0.36, 0.66, 0.26], [0.25, 0.46, 0.89]];
    let state = &models.states[id as usize];
    let uv = |tile: u16, uv: [u8; 2]| models.uv(tile, uv).map(|v| v as f32 / 65535.0);
    let color = |t: usize, k: f32| {
        let c = TINTS[t].map(|v| (v * k * 255.0) as u8);
        [c[0], c[1], c[2], 255]
    };
    if state.quads.iter().all(|q| q.dir == 6) && pack().is_none() {
        if let Some(q) = state.quads.get(2) {
            let c = |a: u8, b: u8| ([x + a as f32 / 128.0 * size, y + b as f32 / 128.0 * size], uv(q.tile, [a, b]));
            r.quad(Sheet::Atlas, [c(0, 0), c(0, 128), c(128, 128), c(128, 0)], color(q.hue(), 1.0));
        }
        return;
    }
    let m = View::of(name, Where::Screen, true).all();
    let mut seen: Vec<_> = state.quads.iter().filter_map(|q| {
        let p: [[f32; 3]; 4] = q.pos.map(|p| {
            let p = p.map(|v| v as f32 / 32.0 - 0.5);
            std::array::from_fn(|i| m[12 + i] + (0..3).map(|k| m[k * 4 + i] * p[k]).sum::<f32>())
        });
        // Its normal: whether it looks this way, and how the light falls on it.
        let e = |a: [f32; 3], b: [f32; 3]| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let (a, b) = (e(p[0], p[1]), e(p[1], p[2]));
        let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let l = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
        (n[2] > 1e-6).then(|| (p, q, p.iter().map(|p| p[2]).sum::<f32>(), if n[1] / l > 0.7 { 1.0 } else if n[0] < 0.0 { 0.78 } else { 0.58 }))
    }).collect();
    seen.sort_by(|a, b| a.2.total_cmp(&b.2));
    for (p, q, _, shade) in seen {
        let corners = std::array::from_fn(|i| ([x + size * (0.5 + p[i][0]), y + size * (0.5 - p[i][1])], uv(q.tile, q.uv[i])));
        r.quad(Sheet::Atlas, corners, color(q.hue(), shade));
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

/// A disk in the corner while the game is being saved: things may go a little slower for that long.
fn sign(r: &mut Renderer, (begun, done): (f32, Option<f32>), failed: bool) {
    let (text, color) = match (done, failed) {
        (None, _) => (["Saving", "Saving.", "Saving..", "Saving..."][(begun * 3.0) as usize % 4], WHITE),
        (_, true) => ("Not saved!", [255, 110, 100, 255]),
        (_, false) => ("Saved", [140, 230, 140, 255]),
    };
    let (x, y) = (WIDTH as f32 - 42.0, 12.0);
    // It breathes while there is something to do, and goes when that is done.
    let alpha = match done {
        None => 175.0 + 80.0 * (begun * 6.0).cos(),
        Some(t) => 255.0 * (2.0 - t).clamp(0.0, 1.0).max(failed as u8 as f32),
    } as u8;
    r.rect(x - 122.0, y - 6.0, 158.0, 40.0, [0, 0, 0, alpha / 2]);
    r.rect(x, y, 28.0, 28.0, [70, 120, 220, alpha]);
    r.rect(x + 7.0, y, 14.0, 10.0, [200, 205, 215, alpha]);
    r.rect(x + 15.0, y + 2.0, 4.0, 6.0, [50, 60, 90, alpha]);
    r.rect(x + 5.0, y + 15.0, 18.0, 13.0, [245, 245, 245, alpha]);
    r.rect(x + 8.0, y + 19.0, 12.0, 2.0, [150, 155, 170, alpha]);
    r.rect(x + 8.0, y + 23.0, 12.0, 2.0, [150, 155, 170, alpha]);
    r.text(x - 114.0, y + 6.0, 2.0, text, [color[0], color[1], color[2], alpha]);
}

pub fn draw(app: &mut App, s: &Stats) {
    let (sim, blocks, models) = (&app.sim, &app.blocks, &app.models);
    let (scenes, reminder) = (app.scenes(), app.reminder());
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
        r.text(16.0, 510.0, 2.0, &format!("Benchmark {}/{}: {}  Circle stops", b.turn + 1, scenes, SCENES[b.scene]), YELLOW);
        r.overlay();
        return;
    }
    if sim.hurt > 6 && sim.survival {
        r.rect(0.0, 0.0, WIDTH as f32, HEIGHT as f32, [200, 20, 20, 60]);
    }
    if sim.slept > 0 {
        r.rect(0.0, 0.0, WIDTH as f32, HEIGHT as f32, [0, 0, 0, (sim.slept * 255 / 20).min(255) as u8]);
    }
    if let Screen::Window(hands) = &app.screen {
        hands.draw(r, sim, blocks, models);
        r.overlay();
        return;
    }
    let (cx, cy) = (WIDTH as f32 / 2.0, HEIGHT as f32 / 2.0);
    // How far the next full blow is, for those that need long.
    let ready = sim.ready();
    if app.screen == Screen::Play && !sim.dead() && ready < 1.0 {
        r.rect(cx - 16.0, cy + 22.0, 32.0, 4.0, [0, 0, 0, 120]);
        r.rect(cx - 16.0, cy + 22.0, 32.0 * ready, 4.0, [230, 230, 230, 230]);
    }
    if app.screen == Screen::Play && !sim.dead() && pack().is_some() {
        r.picture(cx - 15.0, cy - 15.0, 30.0, 30.0, art::picture(Picture::Crosshair));
    } else if app.screen == Screen::Play && !sim.dead() {
        for (w, h, c) in [(20.0, 4.0, [0, 0, 0, 90]), (4.0, 20.0, [0, 0, 0, 90]), (18.0, 2.0, [255, 255, 255, 220]), (2.0, 18.0, [255, 255, 255, 220])] {
            r.rect(cx - w / 2.0, cy - h / 2.0, w, h, c);
        }
    }
    if !matches!(app.screen, Screen::Menu(_) | Screen::Graphics(_) | Screen::Help | Screen::Report) {
        let (left, top, wide) = bar();
        let own = pack().is_none();
        if own {
            for i in 0..BAR {
                slot(r, left + i as f32 * SLOT, top, i == sim.inventory.held);
            }
            for (i, s) in sim.inventory.slots[..BAR].iter().enumerate() {
                item(r, left + i as f32 * SLOT + 8.0, top + 8.0, SLOT - 16.0, *s, blocks, models);
            }
        } else {
            r.picture(left - PIXEL, top - PIXEL, 182.0 * PIXEL, 22.0 * PIXEL, art::picture(Picture::Bar));
            r.picture(left - 2.0 * PIXEL + sim.inventory.held as f32 * wide, top - 2.0 * PIXEL, 24.0 * PIXEL, 23.0 * PIXEL, art::picture(Picture::Chosen));
            for (i, s) in sim.inventory.slots[..BAR].iter().enumerate() {
                item(r, left + i as f32 * wide + 2.0 * PIXEL, top + 2.0 * PIXEL, 16.0 * PIXEL, *s, blocks, models);
            }
        }
        r.settle();
        let (size, step) = if own { (20.0, 19.0) } else { (9.0 * PIXEL, 8.0 * PIXEL) };
        // The game has the bar of experience between the hearts and the things in hand.
        let row = if own { top - size - 5.0 } else { top - 18.0 * PIXEL };
        if sim.survival && !own {
            let (y, part) = (top - 8.0 * PIXEL, (sim.levels.part * 183.0).floor().min(182.0));
            r.picture(left - PIXEL, y, 182.0 * PIXEL, 5.0 * PIXEL, art::picture(Picture::Bar0));
            r.part(left - PIXEL, y, part * PIXEL, 5.0 * PIXEL, art::picture(Picture::Bar1), [0.0, 0.0, part / 182.0, 1.0]);
            if sim.levels.level > 0 {
                let n = sim.levels.level.to_string();
                let (x, y) = ((WIDTH as f32 - width(&n, PIXEL)) / 2.0, y - 6.0 * PIXEL);
                for (dx, dy) in [(PIXEL, 0.0), (-PIXEL, 0.0), (0.0, PIXEL), (0.0, -PIXEL)] {
                    r.text(x + dx, y + dy, PIXEL, &n, [0, 0, 0, 255]);
                }
                r.text(x, y, PIXEL, &n, [128, 255, 32, 255]);
            }
        }
        if sim.survival {
            for i in 0..10 {
                let have = sim.health.ceil() - i as f32 * 2.0;
                let x = left + i as f32 * step;
                r.picture(x, row, size, size, art::picture(Picture::NoHeart));
                if have >= 1.0 {
                    r.picture(x, row, size, size, art::picture(if have >= 2.0 { Picture::Heart } else { Picture::HalfHeart }));
                }
            }
            let right = left + wide * BAR as f32 - size;
            let of = |have: i32, i: i32, all: [Picture; 3]| all[if have >= i * 2 + 2 { 0 } else if have == i * 2 + 1 { 1 } else { 2 }];
            if own {
                r.rect(right + size - 190.0, row + 6.0, 190.0, 8.0, [40, 30, 20, 200]);
                r.rect(right + size - sim.needs.food as f32 * 9.5, row + 6.0, sim.needs.food as f32 * 9.5, 8.0, [200, 130, 60, 255]);
            } else {
                for i in 0..10 {
                    let (x, p) = (right - i as f32 * step, of(sim.needs.food, i, [Picture::Food, Picture::HalfFood, Picture::NoFood]));
                    r.picture(x, row, size, size, art::picture(Picture::NoFood));
                    if p != Picture::NoFood {
                        r.picture(x, row, size, size, art::picture(p));
                    }
                }
                let guard = sim.inventory.guard().0 as i32;
                for i in 0..if guard > 0 { 10 } else { 0 } {
                    r.picture(left + i as f32 * step, row - size - 3.0, size, size, art::picture(of(guard, i, [Picture::Armor, Picture::HalfArmor, Picture::NoArmor])));
                }
            }
            if sim.air < AIR {
                let row = row - size - 3.0;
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
        if let Some((text, left)) = app.notice.filter(|_| app.screen == Screen::Play) {
            middle(r, row - 62.0, 2.0, text, [255, 255, 255, (left * 255.0).min(255.0) as u8]);
        } else if app.named > 0.0 && app.screen == Screen::Play && !sim.inventory.hand().empty() {
            let a = (app.named * 255.0).min(255.0) as u8;
            middle(r, row - 58.0, 2.0, &title(blocks, sim.inventory.hand().item), [255, 255, 255, a]);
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
            } else if let Some(minutes) = reminder {
                middle(r, 40.0, 2.0, &format!("Not saved for {minutes} minutes: START, then Save game"), YELLOW);
            }
        }
        Screen::Catalog(c) => c.draw(r, blocks, models),
        Screen::Window(_) => {}
        Screen::Menu(at) | Screen::Graphics(at) => {
            let first = matches!(app.screen, Screen::Menu(_));
            r.rect(0.0, 0.0, WIDTH as f32, HEIGHT as f32, [0, 0, 0, 110]);
            r.rect(230.0, 56.0, 500.0, 432.0, PANEL);
            r.text(256.0, 74.0, 3.0, if first { "Horizon Vita" } else { "Graphics" }, YELLOW);
            r.text(620.0, 82.0, 1.5, concat!("V", env!("CARGO_PKG_VERSION")), GREY);
            let on = |b: bool| if b { "On" } else { "Off" }.to_string();
            for (i, e) in if first { &MENU[..] } else { &GRAPHICS[..] }.iter().enumerate() {
                let step = (326.0 / MENU.len() as f32).min(26.4);
                let y = 116.0 + i as f32 * step;
                if i == *at {
                    r.rect(244.0, y - 5.0, 472.0, step - 1.0, [80, 88, 116, 255]);
                }
                let (name, value) = match e {
                    Entry::Resume => ("Back to the game", String::new()),
                    Entry::Mode => ("Game mode", if sim.survival { "Survival" } else { "Creative" }.into()),
                    Entry::Fresh => ("New survival, empty hands", if app.sure { "X again" } else { "" }.into()),
                    Entry::Distance => ("Render distance", format!("{} chunks", app.radius)),
                    Entry::Hour => ("Time of day", format!("{:02}:00", (sim.time / 1000 + 6) % 24)),
                    Entry::Clock => ("Day and night pass", on(sim.clock_runs)),
                    Entry::Wild => ("Mobs appear", on(sim.wild)),
                    Entry::Bright => ("Brightness", match app.bright { 0 => "Moody".into(), 10 => "Bright".into(), b => format!("{}%", b * 10) }),
                    Entry::Volume => ("Sound", if app.volume == 0 { "Off".into() } else { format!("{}", app.volume) }),
                    Entry::Music => ("Music", if app.music == 0 { "Off".into() } else { format!("{}", app.music) }),
                    Entry::Numbers => ("Show FPS", on(app.numbers)),
                    Entry::Help => ("Controls", String::new()),
                    Entry::Graphics => ("Graphics", String::new()),
                    Entry::Moving => ("Moving fire, water, lava", on(app.moving)),
                    Entry::Particles => ("Particles", ["Off", "Fewer", "All"][sim.dust as usize].into()),
                    Entry::Bobbing => ("View bobbing", on(app.bobbing)),
                    Entry::Blasts => ("Explosions", if app.at_once { "At once" } else { "Bit by bit" }.into()),
                    Entry::Plants => ("Grass and flowers", ["Near", "Half way", "Far"][app.plants as usize].into()),
                    Entry::Back => ("Back", String::new()),
                    Entry::Bench => ("Benchmark, 5 minutes", String::new()),
                    Entry::Autosave => ("Autosave", if app.autosave == 0 { "Off".into() } else { format!("Every {} min", app.autosave) }),
                    Entry::Save => ("Save game", match (app.stream.saving(), app.was_saved, (app.since_save / 60.0) as u32) {
                        (true, ..) => "Saving...".into(),
                        (_, true, 0) => "Saved".into(),
                        (_, false, _) => "Not saved yet".into(),
                        (_, _, n) => format!("{n} min ago"),
                    }),
                };
                r.text(256.0, y, 2.0, name, WHITE);
                r.text(700.0 - width(&value, 2.0), y, 2.0, &value, YELLOW);
            }
            match &app.stream.trouble {
                Some(e) => r.text(256.0, 462.0, 1.5, &format!("Not saved: {}", e.chars().take(38).collect::<String>()), [255, 110, 100, 255]),
                None => r.text(256.0, 462.0, 1.5, if app.autosave == 0 { "Nothing is saved by itself.   Left / right change" } else { "Left / right change" }, GREY),
            }
        }
        Screen::Help => {
            const LINES: [(&str, &str); 14] = [
                ("Left stick", "Walk, twice forward to run"),
                ("Right stick", "Look"),
                ("R", "Break, hit"),
                ("L", "Place, use, open, feed; hold to eat or draw a bow"),
                ("X", "Jump, twice to fly (creative)"),
                ("Circle", "Sneak, fly down"),
                ("Triangle", "Inventory and crafting, or all items (creative)"),
                ("Square", "Take the block looked at (creative)"),
                ("Left / right", "Choose from the bar, or touch it"),
                ("Down", "Inventory and crafting in creative too"),
                ("Up", "Run on or off"),
                ("Start", "Menu"),
                ("Select", "FPS and other numbers"),
                ("In a window", "X take or put, Square half or one, Triangle send"),
            ];
            r.rect(110.0, 60.0, 740.0, 424.0, PANEL);
            r.text(140.0, 78.0, 3.0, "Controls", YELLOW);
            for (i, (a, b)) in LINES.iter().enumerate() {
                let y = 122.0 + i as f32 * 24.0;
                r.text(140.0, y, 2.0, a, YELLOW);
                r.text(320.0, y + 1.0, 1.75, b, WHITE);
            }
            r.text(140.0, 462.0, 1.5, "Circle closes", GREY);
        }
        Screen::Report => {
            let step = (500.0 / app.report.len().max(1) as f32).min(26.0);
            let h = app.report.len() as f32 * step + 24.0;
            let y = ((HEIGHT as f32 - h) / 2.0).max(0.0);
            r.rect(20.0, y, WIDTH as f32 - 40.0, h, [0, 0, 0, 190]);
            for (i, line) in app.report.iter().enumerate() {
                r.text(34.0, y + 14.0 + i as f32 * step, 1.75, line, if i == 0 { YELLOW } else { WHITE });
            }
        }
    }
    if let Some(state) = app.sign {
        sign(r, state, app.stream.trouble.is_some());
    }
    r.overlay();
}
