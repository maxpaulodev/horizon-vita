//! What lies over the world: the bar, hearts, the bag, the menu and the numbers.
use crate::bag::Room;
use crate::app::{App, Draft, Entry, GRAPHICS, HINT, MENU, SCENES, Screen};
use crate::worlds::{Page, Worlds};
use crate::render::{HEIGHT, Renderer, Sheet, Stats, WIDTH};
use horizon_vita_core::art::{self, Patch, Picture, State};
use horizon_vita_core::blocks::Blocks;
use horizon_vita_core::effects as fx;
use horizon_vita_core::items::{self, BAR, Stack, Thing};
use horizon_vita_core::wares::{self, Category};
use horizon_vita_core::font;
use horizon_vita_core::mesh::Models;
use horizon_vita_core::pack::{View, Where, pack};
use horizon_vita_core::sim::{AIR, Sim};
use horizon_vita_core::special;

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

/// What a stack is called: the name it was given, or the thing's own.
pub fn called(blocks: &Blocks, s: &Stack) -> String {
    let e = s.more.get();
    if !e.name.is_empty() {
        return e.name.clone();
    }
    let name = title(blocks, s.item);
    // `PotionItem.getName`.
    match s.name() {
        "potion" | "splash_potion" | "lingering_potion" | "tipped_arrow" => {
            let kind = match s.name() { "splash_potion" => "Splash ", "lingering_potion" => "Lingering ", _ => "" };
            let what = if s.name() == "tipped_arrow" { "Arrow" } else { "Potion" };
            match wares::potion_name(e.potion) {
                "" => format!("{kind}Uncraftable {what}"),
                "water" if what == "Arrow" => "Arrow of Splashing".into(),
                "water" => format!("{kind}Water Bottle"),
                n @ ("mundane" | "thick" | "awkward") => format!("{} {kind}{what}", spelled(n)),
                n => format!("{kind}{what} of {}", match n {
                    "swiftness" | "slowness" | "strength" | "healing" | "harming" | "leaping" | "regeneration" | "poison" | "weakness" | "luck" | "infested" => spelled(n),
                    "fire_resistance" => "Fire Resistance".into(),
                    "turtle_master" => "the Turtle Master".into(),
                    "wind_charged" => "Wind Charging".into(),
                    "weaving" => "Weaving".into(),
                    "oozing" => "Oozing".into(),
                    n => spelled(n),
                }),
            }
        }
        _ => name,
    }
}
/// `ItemStack.getStyledHoverName`: white, yellow, aqua, light purple; one rarer with an enchantment.
pub fn rarity(s: &Stack) -> [u8; 4] {
    let mut n = s.info().map_or(0, |i| i.rarity);
    if !s.more.get().enchants.is_empty() && s.name() != "enchanted_book" {
        n = if n >= 2 { 3 } else { 2 };
    }
    [WHITE, [255, 255, 85, 255], [85, 255, 255, 255], [255, 85, 255, 255]][n.min(3) as usize]
}
/// What else is told of a thing under its name.
pub fn lore(s: &Stack, blocks: &Blocks) -> Vec<(String, [u8; 4])> {
    const DULL: [u8; 4] = [170, 170, 170, 255];
    const BLUE: [u8; 4] = [85, 85, 255, 255];
    const RED: [u8; 4] = [255, 85, 85, 255];
    let e = s.more.get();
    let mut out = Vec::new();
    if matches!(s.name(), "potion" | "splash_potion" | "lingering_potion" | "tipped_arrow") {
        let part = match s.name() { "tipped_arrow" => 8, "lingering_potion" => 4, _ => 1 };
        let all = fx::of_potion(e.potion, &e.effects);
        for f in &all {
            let w = &wares::effects()[f.kind as usize];
            let level = if f.amp > 0 { [" II", " III", " IV", " V", " VI"][(f.amp as usize - 1).min(4)] } else { "" };
            let time = if w.instant || f.ticks < 20 { String::new() } else { let t = f.ticks / part / 20; format!(" ({}:{:02})", t / 60, t % 60) };
            out.push((format!("{}{level}{time}", spelled(w.id)), if w.category == Category::Harmful { RED } else { BLUE }));
        }
        if all.is_empty() {
            out.push(("No Effects".into(), DULL));
        }
    }
    for &(k, level) in &e.enchants {
        let w = &wares::enchants()[k as usize];
        out.push((w.title(level), if w.is('c') { RED } else { DULL }));
    }
    if let Some((metal, pattern)) = e.trim {
        let l = wares::lists();
        out.push((format!("Upgrade: {} Armor Trim", l.trims.get(pattern as usize).map_or(String::new(), |t| spelled(t))), DULL));
        out.push((format!("  {} Material", l.materials.get(metal as usize).map_or(String::new(), |t| spelled(t))), DULL));
    }
    if e.color != 0 {
        out.push(("Dyed".into(), DULL));
    }
    if !e.author.is_empty() {
        out.push((format!("by {}", e.author), DULL));
    }
    if s.name() == "firework_rocket" && e.flight > 0 {
        out.push((format!("Flight Duration: {}", e.flight), DULL));
    }
    for b in &e.bursts {
        out.push((["Small Ball", "Large Ball", "Star-shaped", "Creeper-shaped", "Burst"][b.shape.min(4) as usize].into(), DULL));
    }
    if e.horn > 0 && let Some(h) = wares::lists().horns.get(e.horn as usize - 1) {
        out.push((spelled(h.name.trim_end_matches("_goat_horn")), DULL));
    }
    if let Some(p) = (e.picture as usize).checked_sub(1).and_then(|i| wares::lists().paintings.get(i)) {
        out.push((spelled(&p.name), [255, 255, 85, 255]));
        out.push((format!("{}x{}", p.wide, p.high), DULL));
    }
    for &(p, c) in &e.layers {
        let n = wares::lists().patterns.get(p as usize).map_or(String::new(), |t| spelled(t));
        out.push((format!("{} {n}", spelled(horizon_vita_core::looks::COLORS[c as usize % 16])), DULL));
    }
    if s.name().ends_with("bundle") {
        out.push((if e.inside.is_empty() { "Can hold a mixed stack of items".into() } else { format!("{}/64", special::load(s)) }, DULL));
    } else if !e.inside.is_empty() {
        for (_, s) in e.inside.iter().take(5) {
            out.push((format!("{} x{}", called(blocks, s), s.count), WHITE));
        }
        if e.inside.len() > 5 {
            out.push((format!("and {} more...", e.inside.len() - 5), DULL));
        }
    }
    if e.map > 0 {
        out.push((format!("Id #{}", e.map - 1), DULL));
    }
    if e.target.is_some() && s.name() == "compass" {
        out.push(("Lodestone".into(), DULL));
    }
    out
}
/// What lies over the eyes: frost, a pumpkin, a spyglass, and a totem that has just saved one.
fn veils(r: &mut Renderer, sim: &Sim, first: bool) {
    let (w, h) = (WIDTH as f32, HEIGHT as f32);
    if first && sim.zoom() < 0.5 {
        if let Some(p) = art::named("misc/spyglass_scope") {
            let side = h * 1.05;
            let (x, y) = ((w - side) / 2.0, (h - side) / 2.0);
            r.picture(x, y, side, side, p);
            for (a, b) in [(0.0, x + 1.0), (x + side - 1.0, w)] {
                r.rect(a, 0.0, b - a, h, [0, 0, 0, 255]);
            }
        }
    } else if first && sim.inventory.armor[0].name() == "" && !sim.inventory.armor[0].empty() && let Some(p) = art::named("misc/pumpkinblur") {
        r.picture(0.0, 0.0, w, h, p);
    }
    if sim.frozen > 0 && let Some(p) = art::named("misc/powder_snow_outline") {
        r.tinted(0.0, 0.0, w, h, p, [255, 255, 255, (sim.frozen.min(140) * 255 / 140) as u8]);
    }
    if sim.revived > 0 && let Some(t) = Thing::named("totem_of_undying") {
        // `GameRenderer.renderItemActivationAnimation`, without its turning.
        let t2 = (40 - sim.revived) as f32 / 40.0;
        let size = 60.0 + 260.0 * (t2 * std::f32::consts::PI).sin();
        r.picture((w - size) / 2.0, (h - size) / 2.0, size, size, art::icon(t));
    }
}
/// A book's page: 114 pixels to a line and fourteen lines (`BookViewScreen`).
fn book(r: &mut Renderer, sim: &Sim, page: usize) {
    let Some((s, stand)) = sim.reading else { return };
    const K: f32 = 2.5;
    let (left, top) = ((WIDTH as f32 - 192.0 * K) / 2.0, 12.0);
    match art::named("gui/book") {
        Some(p) => r.picture(left, top, 192.0 * K, 192.0 * K, Patch(p.0, p.1, 192, 192)),
        None => r.rect(left, top, 192.0 * K, 192.0 * K, [240, 230, 200, 255]),
    }
    let e = s.more.get();
    let writes = s.name() == "writable_book" && stand.is_none();
    let of = format!("Page {} of {}", page + 1, e.pages.len().max(page + 1));
    r.text(left + (148.0 - width(&of, 1.0)) * K, top + 18.0 * K, K, &of, [0, 0, 0, 255]);
    let text = e.pages.get(page).map_or("", String::as_str);
    for (i, l) in wrapped(text, 114.0).iter().take(14).enumerate() {
        r.text(left + 36.0 * K, top + (30.0 + i as f32 * 9.0) * K, K, l, [0, 0, 0, 255]);
    }
    let keys = if writes { "X write   Triangle sign it   Left / right turn the page   Circle close" } else if stand.is_some() { "Left / right turn the page   Square take the book   Circle close" } else { "Left / right turn the page   Circle close" };
    middle(r, HEIGHT as f32 - 26.0, 2.0, keys, WHITE);
}
/// Text in lines no wider than so much, broken between words where that goes.
pub fn wrapped(text: &str, wide: f32) -> Vec<String> {
    let mut out = Vec::new();
    for part in text.split('\n') {
        let mut line = String::new();
        for word in part.split_inclusive(' ') {
            if width(&line, 1.0) + width(word.trim_end(), 1.0) > wide && !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            for c in word.chars() {
                if width(&line, 1.0) + font::letter(c).1 > wide && c != ' ' {
                    out.push(std::mem::take(&mut line));
                }
                line.push(c);
            }
        }
        out.push(line);
    }
    out
}
/// The effects at work, as little pictures at the upper right (`Gui.renderEffects`).
fn effects(r: &mut Renderer, sim: &Sim) {
    let Some(back) = art::named("gui/sprites/hud/effect_background") else { return };
    let mut n = [0.0, 0.0];
    for e in sim.ills.shown() {
        let w = &wares::effects()[e.kind as usize];
        let Some(p) = art::named(&format!("mob_effect/{}", w.id)) else { continue };
        let row = (w.category == Category::Harmful) as usize;
        n[row] += 1.0;
        let (x, y) = (WIDTH as f32 - n[row] * 50.0 - 4.0, 6.0 + row as f32 * 52.0);
        r.picture(x, y, 48.0, 48.0, back);
        // One that ends soon blinks.
        let alpha = if e.ticks > 0 && e.ticks <= 200 { (((e.ticks as f32 * 0.31).cos() * 0.35 + 0.65) * 255.0) as u8 } else { 255 };
        r.tinted(x + 6.0, y + 6.0, 36.0, 36.0, p, [255, 255, 255, alpha]);
    }
}
/// A place of the lists: its ground. What lies in it is drawn by [`item`] after all of them.
pub fn slot(r: &mut Renderer, x: f32, y: f32, on: bool) {
    if on {
        r.rect(x, y, SLOT, SLOT, WHITE);
    }
    r.rect(x + 2.0, y + 2.0, SLOT - 4.0, SLOT - 4.0, if on { [74, 80, 100, 255] } else { [12, 14, 20, 150] });
}
/// Pictures and numbers are held back: the renderer has to `settle` after a row of these.
pub fn item(r: &mut Renderer, x: f32, y: f32, size: f32, s: Stack, sim: &Sim, blocks: &Blocks, models: &Models) {
    if s.empty() {
        return;
    }
    let name = blocks.get(if Thing::of(s.item).is_some() { 0 } else { s.item }).block;
    let layers = art::layers(&s, name, State { dial: sim.dial(&s, None), ..Default::default() });
    if layers.first().is_none() {
        block(r, x, y, size, blocks.shown(s.item), name, models);
        if name.ends_with("_banner") {
            cloth(r, [x, y, size], name, &s.more.get().layers);
        }
    }
    for (p, c) in layers.iter() {
        r.tinted_late(x, y, size, size, p, [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]);
    }
    if layers.foil {
        // The game lays a moving picture over it; here the thing itself gleams, brighter and darker in turn.
        let t = (sim.ticks as f32 * 0.09 + x * 0.02).sin();
        for (p, _) in layers.iter() {
            r.tinted_late(x, y, size, size, p, [150, 70, 255, (70.0 + 38.0 * t) as u8]);
        }
    }
    let worn = Thing::of(s.item).filter(|t| s.worn > 0 && t.item().lasts > 0);
    let load = if s.name().ends_with("bundle") { special::load(&s) } else { 0 };
    let waits = sim.cooling(s.item);
    if worn.is_none() && s.count < 2 && load == 0 && waits <= 0.0 {
        return;
    }
    r.over(|r| {
        // How much is left of a tool, or in a bundle, as a bar under it.
        let k = size / 16.0;
        let mut bar = |left: f32, color: [u8; 4]| {
            r.rect(x + 2.0 * k, y + 13.0 * k, 13.0 * k, 2.0 * k, [0, 0, 0, 255]);
            r.rect(x + 2.0 * k, y + 13.0 * k, (13.0 * left).round() * k, k, color);
        };
        if let Some(t) = worn {
            let left = 1.0 - s.worn as f32 / t.item().lasts as f32;
            bar(left, [(255.0 * (2.0 - 2.0 * left).min(1.0)) as u8, (255.0 * (2.0 * left).min(1.0)) as u8, 0, 255]);
        }
        if load > 0 {
            bar((load as f32 / 64.0).min(1.0), if load >= 64 { [255, 85, 85, 255] } else { [112, 117, 255, 255] });
        }
        if waits > 0.0 {
            r.rect(x, y + size * (1.0 - waits), size, size * waits, [255, 255, 255, 127]);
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
/// The patterns of a banner on its picture, where its cloth is.
fn cloth(r: &mut Renderer, [x, y, size]: [f32; 3], name: &str, layers: &[(u8, u8)]) {
    let m = View::of(name, Where::Screen, true).all();
    let at = |a: f32, b: f32| {
        let p = [a / 24.0, (44.0 - b) / 24.0 - 0.5, 2.0 / 24.0];
        let q: [f32; 2] = std::array::from_fn(|i| m[12 + i] + (0..3).map(|k| m[k * 4 + i] * p[k]).sum::<f32>());
        [x + size * (0.5 + q[0]), y + size * (0.5 - q[1])]
    };
    let corners = [at(-10.0, 0.0), at(-10.0, 40.0), at(10.0, 40.0), at(10.0, 0.0)];
    for (pattern, color) in layers {
        let Some(p) = horizon_vita_core::wares::lists().patterns.get(*pattern as usize).and_then(|n| art::named(&format!("entity/banner/{n}"))) else { continue };
        let c = horizon_vita_core::looks::dye(*color).map(|v| (v * 255.0) as u8);
        r.bent_late(corners, art::Patch(p.0 + 1, p.1 + 1, 20, 40), [c[0], c[1], c[2], 255]);
    }
}
/// The green of grass and leaves and the blue of water where there is no land around.
pub const TINTS: [[f32; 3]; 4] = [[1.0; 3], [0.49, 0.74, 0.4], [0.36, 0.66, 0.26], [0.25, 0.46, 0.89]];
/// A block as the game shows it in a slot: its shape turned, seen from the front, lit from the upper left.
fn block(r: &mut Renderer, x: f32, y: f32, size: f32, id: u16, name: &str, models: &Models) {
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
        (n[2] > 1e-6 && q.hue() != 3).then(|| (p, q, p.iter().map(|p| p[2]).sum::<f32>(), if n[1] / l > 0.7 { 1.0 } else if n[0] < 0.0 { 0.78 } else { 0.58 }))
    }).collect();
    seen.sort_by(|a, b| a.2.total_cmp(&b.2));
    for (p, q, _, shade) in seen {
        let corners = std::array::from_fn(|i| ([x + size * (0.5 + p[i][0]), y + size * (0.5 - p[i][1])], uv(q.tile, q.uv[i])));
        r.quad(Sheet::Atlas, corners, color(q.hue(), shade));
    }
}

pub fn loading(r: &mut Renderer, part: f32, what: &str) {
    r.clear();
    r.text(330.0, 220.0, 4.0, "Horizon Vita", WHITE);
    r.rect(330.0, 280.0, 300.0, 10.0, [255, 255, 255, 50]);
    r.rect(330.0, 280.0, 300.0 * part, 10.0, YELLOW);
    r.text(330.0, 300.0, 2.0, what, WHITE);
    r.overlay();
}

/// A world that cannot be played, and the way to the others.
pub fn lost(app: &mut App) {
    let App { render: r, worlds: all, draft, lost, notice, sure, .. } = app;
    r.clear();
    if let Screen::Worlds(page) = app.screen {
        worlds(r, page, all, draft, lost.as_deref(), notice.as_ref().map(|n| &*n.0), *sure);
    }
    r.overlay();
}
/// The frame of a page of the menu.
fn page(r: &mut Renderer, title: &str) {
    r.rect(0.0, 0.0, WIDTH as f32, HEIGHT as f32, [0, 0, 0, 110]);
    r.rect(230.0, 56.0, 500.0, 432.0, PANEL);
    r.text(256.0, 74.0, 3.0, title, YELLOW);
}
/// A line of it, marked if the pointer is there.
fn line(r: &mut Renderer, y: f32, step: f32, here: bool, name: &str, value: &str) {
    if here {
        r.rect(244.0, y - 5.0, 472.0, step - 1.0, [80, 88, 116, 255]);
    }
    r.text(256.0, y, 2.0, name, WHITE);
    r.text(700.0 - width(value, 2.0), y, 2.0, value, YELLOW);
}
fn worlds(r: &mut Renderer, at: Page, there: &Worlds, d: &Draft, lost: Option<&str>, notice: Option<&str>, sure: bool) {
    const STEP: f32 = 26.0;
    /// So many worlds are seen at once.
    const SEEN: usize = 12;
    let (all, open) = (&there.list, there.at());
    let y = |i: usize| 116.0 + i as f32 * STEP;
    let mut foot = "Circle goes back".to_string();
    match at {
        Page::List(row) => {
            page(r, "Worlds");
            let first = row.saturating_sub(SEEN - 1);
            for (i, w) in all.iter().enumerate().skip(first).take(SEEN) {
                line(r, y(i - first), STEP, i == row, &w.name, if i == open { "Open" } else { "" });
            }
            if all.len() < first + SEEN {
                line(r, y(all.len() - first), STEP, row == all.len(), "Create a new world", "");
            }
        }
        Page::One(i, row) => {
            let Some(w) = all.get(i) else { return };
            page(r, &w.name);
            line(r, y(0), STEP, row == 0, if i == open && lost.is_none() { "Back to the game" } else { "Play" }, "");
            line(r, y(1), STEP, row == 1, "Rename", "");
            line(r, y(2), STEP, row == 2, "Delete for ever", if sure { "X again" } else if i == open { "It is open" } else { "" });
            line(r, y(3), STEP, row == 3, "Back", "");
            r.text(256.0, y(5), 2.0, "Seed", GREY);
            r.text(256.0, y(6), 2.0, &w.seed.to_string(), WHITE);
            foot = "The game starts again to go to another world".into();
        }
        Page::New(row) => {
            page(r, "New world");
            let short = |s: &str, or: &str| if s.is_empty() { or.to_string() } else { s.chars().take(22).collect() };
            line(r, y(0), STEP, row == 0, "Name", &short(&d.name, "New World"));
            line(r, y(1), STEP, row == 1, "Seed", &short(&d.seed, "Random"));
            line(r, y(2), STEP, row == 2, "Game mode", if d.creative { "Creative" } else { "Survival" });
            line(r, y(3), STEP, row == 3, "Create", "");
            line(r, y(4), STEP, row == 4, "Back", "");
            foot = "Saves the open world, then starts the game again".into();
        }
    }
    match lost {
        Some(e) => {
            r.text(256.0, 436.0, 1.5, "This world cannot be made:", [255, 110, 100, 255]);
            r.text(256.0, 462.0, 1.5, &e.chars().take(56).collect::<String>(), [255, 110, 100, 255]);
        }
        None => match notice {
            Some(text) => r.text(256.0, 462.0, 1.5, text, YELLOW),
            None => r.text(256.0, 462.0, 1.5, &foot, GREY),
        },
    }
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
    let room = Room { sim, blocks, models, world: &app.stream };
    if let Screen::Window(hands) = &app.screen {
        hands.draw(r, room);
        r.overlay();
        return;
    }
    let first = app.camera == 0;
    if let Screen::Creative(c) = &app.screen {
        c.draw(r, room, &app.bars);
        r.overlay();
        return;
    }
    veils(r, sim, first);
    let (cx, cy) = (WIDTH as f32 / 2.0, HEIGHT as f32 / 2.0);
    // How far the next full blow is, for those that need long.
    let ready = sim.ready();
    if !first {
        // `Hud.extractCrosshair`: only one's own eyes aim.
    } else if app.screen == Screen::Play && !sim.dead() && ready < 1.0 {
        r.rect(cx - 16.0, cy + 22.0, 32.0, 4.0, [0, 0, 0, 120]);
        r.rect(cx - 16.0, cy + 22.0, 32.0 * ready, 4.0, [230, 230, 230, 230]);
    }
    if !first {
    } else if app.screen == Screen::Play && !sim.dead() && pack().is_some() {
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
                item(r, left + i as f32 * SLOT + 8.0, top + 8.0, SLOT - 16.0, *s, sim, blocks, models);
            }
        } else {
            r.picture(left - PIXEL, top - PIXEL, 182.0 * PIXEL, 22.0 * PIXEL, art::picture(Picture::Bar));
            r.picture(left - 2.0 * PIXEL + sim.inventory.held as f32 * wide, top - 2.0 * PIXEL, 24.0 * PIXEL, 23.0 * PIXEL, art::picture(Picture::Chosen));
            for (i, s) in sim.inventory.slots[..BAR].iter().enumerate() {
                item(r, left + i as f32 * wide + 2.0 * PIXEL, top + 2.0 * PIXEL, 16.0 * PIXEL, *s, sim, blocks, models);
            }
        }
        // What the other hand holds, left of the bar.
        if !sim.inventory.off.empty() {
            let x = left - if own { 56.0 } else { 29.0 * PIXEL };
            match art::named("gui/sprites/hud/hotbar_offhand_left") {
                Some(p) => r.picture(x - PIXEL, top - 2.0 * PIXEL, 29.0 * PIXEL, 24.0 * PIXEL, p),
                None => slot(r, x, top, false),
            }
            item(r, x + 2.0 * PIXEL, top + 2.0 * PIXEL, 16.0 * PIXEL, sim.inventory.off, sim, blocks, models);
        }
        r.settle();
        effects(r, sim);
        let (size, step) = if own { (20.0, 19.0) } else { (9.0 * PIXEL, 8.0 * PIXEL) };
        // The game has the bar of experience between the hearts and the things in hand.
        let row = if own { top - size - 5.0 } else { top - 18.0 * PIXEL };
        let leap = sim.leap_ready();
        if let (Some(leap), Some(back), Some(full)) = (leap, art::named("gui/sprites/hud/jump_bar_background"), art::named("gui/sprites/hud/jump_bar_progress")) {
            // On a horse the bar tells how far it will leap.
            let (y, part) = (top - 8.0 * PIXEL, (leap.clamp(0.0, 1.0) * 183.0).floor().min(182.0));
            r.picture(left - PIXEL, y, 182.0 * PIXEL, 5.0 * PIXEL, back);
            r.part(left - PIXEL, y, part * PIXEL, 5.0 * PIXEL, full, [0.0, 0.0, part / 182.0, 1.0]);
        }
        if sim.survival && !own && leap.is_none() {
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
            // `Gui.renderHearts`: poisoned, withered and frozen ones look so, and what absorbs blows comes after.
            let kind = if sim.ills.has(fx::POISON) { "poisoned" } else if sim.ills.has(fx::WITHER) { "withered" } else if sim.frozen >= 140 { "frozen" } else { "" };
            let heart = |kind: &str, half: bool| art::named(&format!("gui/sprites/hud/heart/{kind}_{}", if half { "half" } else { "full" }));
            let most = ((20.0 + 4.0 * sim.ills.level(fx::HEALTH_BOOST) as f32) / 2.0).ceil() as i32;
            let all = most + (sim.spare / 2.0).ceil() as i32;
            for i in 0..all {
                let (x, y) = (left + (i % 10) as f32 * step, row - (i / 10) as f32 * (size + 1.0));
                r.picture(x, y, size, size, art::picture(Picture::NoHeart));
                let spare = i >= most;
                let have = if spare { sim.spare.ceil() - (i - most) as f32 * 2.0 } else { sim.health.ceil() - i as f32 * 2.0 };
                if have >= 1.0 {
                    let half = have < 2.0;
                    let special = if spare { heart("absorbing", half) } else if kind.is_empty() { None } else { heart(kind, half) };
                    r.picture(x, y, size, size, special.unwrap_or(art::picture(if half { Picture::HalfHeart } else { Picture::Heart })));
                }
            }
            let hearts = (all - 1) / 10;
            let right = left + wide * BAR as f32 - size;
            let of = |have: i32, i: i32, all: [Picture; 3]| all[if have >= i * 2 + 2 { 0 } else if have == i * 2 + 1 { 1 } else { 2 }];
            if own {
                r.rect(right + size - 190.0, row + 6.0, 190.0, 8.0, [40, 30, 20, 200]);
                r.rect(right + size - sim.needs.food as f32 * 9.5, row + 6.0, sim.needs.food as f32 * 9.5, 8.0, [200, 130, 60, 255]);
            } else if let Some((health, most)) = sim.steed() {
                // `renderVehicleHealth`: its hearts take the food's place.
                let n = ((most + 0.5) as i32 / 2).min(30);
                for i in 0..n {
                    let (x, y) = (right - (i % 10) as f32 * step, row - (i / 10) as f32 * (size + 1.0));
                    let have = health.ceil() - i as f32 * 2.0;
                    let picture = |n: &str| art::named(&format!("gui/sprites/hud/heart/vehicle_{n}"));
                    for p in [picture("container"), if have >= 2.0 { picture("full") } else if have >= 1.0 { picture("half") } else { None }].into_iter().flatten() {
                        r.picture(x, y, size, size, p);
                    }
                }
            } else {
                let ill = sim.ills.has(fx::HUNGER);
                for i in 0..10 {
                    let (x, p) = (right - i as f32 * step, of(sim.needs.food, i, [Picture::Food, Picture::HalfFood, Picture::NoFood]));
                    if let (true, Some(empty)) = (ill, art::named("gui/sprites/hud/food_empty_hunger")) {
                        r.picture(x, row, size, size, empty);
                        let name = match p { Picture::Food => "gui/sprites/hud/food_full_hunger", Picture::HalfFood => "gui/sprites/hud/food_half_hunger", _ => "" };
                        if let Some(p) = art::named(name) {
                            r.picture(x, row, size, size, p);
                        }
                        continue;
                    }
                    r.picture(x, row, size, size, art::picture(Picture::NoFood));
                    if p != Picture::NoFood {
                        r.picture(x, row, size, size, art::picture(p));
                    }
                }
            }
            if !own {
                let guard = sim.inventory.guard().0 as i32;
                for i in 0..if guard > 0 { 10 } else { 0 } {
                    r.picture(left + i as f32 * step, row - (size + 1.0) * (hearts + 1) as f32 - 2.0, size, size, art::picture(of(guard, i, [Picture::Armor, Picture::HalfArmor, Picture::NoArmor])));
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
        if let Some((text, left)) = app.notice.as_ref().filter(|_| app.screen == Screen::Play) {
            middle(r, row - 62.0, 2.0, text, [255, 255, 255, (left * 255.0).min(255.0) as u8]);
        } else if app.named > 0.0 && app.screen == Screen::Play && !sim.inventory.hand().empty() {
            let a = (app.named * 255.0).min(255.0) as u8;
            let s = sim.inventory.hand();
            let c = rarity(&s);
            middle(r, row - 58.0, 2.0, &called(blocks, &s), [c[0], c[1], c[2], a]);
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
        Screen::Catalog(c) => c.draw(r, sim, blocks, models),
        Screen::Window(_) | Screen::Creative(_) => {}
        Screen::Book(page) => book(r, sim, *page),
        Screen::Menu(at) | Screen::Graphics(at) => {
            let first = matches!(app.screen, Screen::Menu(_));
            page(r, if first { "Horizon Vita" } else { "Graphics" });
            r.text(620.0, 82.0, 1.5, concat!("V", env!("CARGO_PKG_VERSION")), GREY);
            let on = |b: bool| if b { "On" } else { "Off" }.to_string();
            for (i, e) in if first { &MENU[..] } else { &GRAPHICS[..] }.iter().enumerate() {
                let step = (326.0 / MENU.len() as f32).min(26.4);
                let (name, value) = match e {
                    Entry::Resume => ("Back to the game", String::new()),
                    Entry::Mode => ("Game mode", if sim.survival { "Survival" } else { "Creative" }.into()),
                    Entry::Fresh => ("New survival, empty hands", if app.sure { "X again" } else { "" }.into()),
                    Entry::Worlds => ("Worlds", app.worlds.now().map_or(String::new(), |w| w.name.clone())),
                    Entry::Distance => ("Real land", format!("{} chunks", app.radius)),
                    Entry::Afar => ("Far land", match app.afar { 0 => "Off".into(), n => format!("{n} chunks") }),
                    Entry::Hour => ("Time of day", format!("{:02}:00", (sim.time / 1000 + 6) % 24)),
                    Entry::Clock => ("Day and night pass", on(sim.clock_runs)),
                    Entry::Wild => ("Mobs appear", on(sim.wild)),
                    Entry::Bright => ("Brightness", match app.bright { 0 => "Moody".into(), 10 => "Bright".into(), b => format!("{}%", b * 10) }),
                    Entry::Volume => ("Sound", if app.volume == 0 { "Off".into() } else { format!("{}", app.volume) }),
                    Entry::Music => ("Music", if app.music == 0 { "Off".into() } else { format!("{}", app.music) }),
                    Entry::Numbers => ("Show FPS", on(app.numbers)),
                    Entry::Camera => ("Camera", ["First person", "Third person, back", "Third person, front"][app.camera as usize].into()),
                    Entry::Help => ("Controls", String::new()),
                    Entry::Graphics => ("Graphics", String::new()),
                    Entry::Moving => ("Moving fire, water, lava", on(app.moving)),
                    Entry::Particles => ("Particles", ["Off", "Fewer", "All"][sim.dust as usize].into()),
                    Entry::Bobbing => ("View bobbing", on(app.bobbing)),
                    Entry::Blasts => ("Explosions", if app.at_once { "At once" } else { "Bit by bit" }.into()),
                    Entry::Plants => ("Grass and flowers", ["Near", "Half way", "Far"][app.plants as usize].into()),
                    Entry::Joined => ("Join faces far off", on(app.stream.joined())),
                    Entry::Lying => ("Items on the ground", if app.simple { "2D" } else { "3D" }.into()),
                    Entry::Rate => ("FPS limit", if app.limit == 0 { "None".into() } else { app.limit.to_string() }),
                    Entry::Density => ("Mob density", format!("{}%", sim.density)),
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
                line(r, 116.0 + i as f32 * step, step, i == *at, name, &value);
            }
            match &app.stream.trouble {
                Some(e) => r.text(256.0, 462.0, 1.5, &format!("Not saved: {}", e.chars().take(38).collect::<String>()), [255, 110, 100, 255]),
                None => r.text(256.0, 462.0, 1.5, if app.autosave == 0 { "Nothing is saved by itself.   Left / right change" } else { "Left / right change" }, GREY),
            }
        }
        Screen::Worlds(at) => worlds(r, *at, &app.worlds, &app.draft, None, app.notice.as_ref().map(|n| &*n.0), app.sure),
        Screen::Help => {
            const LINES: [(&str, &str); 16] = [
                ("Left stick", "Walk, twice forward to run"),
                ("Right stick", "Look"),
                ("R", "Break, hit"),
                ("L", "Place, use, open, feed; hold to eat or draw a bow"),
                ("X", "Jump, twice to fly (creative)"),
                ("Circle", "Sneak, fly down"),
                ("Triangle", "Inventory and crafting, or all items (creative)"),
                ("Square", "Take the block looked at (creative)"),
                ("Left / right", "Choose from the bar, or touch it"),
                ("Down", "Throw away, held for all (survival); inventory (creative)"),
                ("Square", "Swap the two hands (survival)"),
                ("Up", "Run on or off"),
                ("Start", "Menu"),
                ("Select", "Camera; held: FPS and other numbers"),
                ("In a window", "X take or put, Square half or one, Triangle send"),
                ("On a mount", "Hold X to leap, Circle to get off, L with Circle: its bag"),
            ];
            r.rect(110.0, 60.0, 740.0, 424.0, PANEL);
            r.text(140.0, 78.0, 3.0, "Controls", YELLOW);
            for (i, (a, b)) in LINES.iter().enumerate() {
                let y = 116.0 + i as f32 * 21.5;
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
