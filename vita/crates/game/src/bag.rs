//! What the player's own screens have in common: the player himself as he stands in them, what works on him beside them
//! (`EntityPortraitWidget`, `EffectsInInventory`), frames that stretch, and the note on what the pointer is on.
use crate::hud::{self, GREY, WHITE, item, width};
use crate::render::{HEIGHT, Renderer, WIDTH};
use crate::things::Stage;
use horizon_vita_core::art::{self, Patch};
use horizon_vita_core::blocks::{Blocks, World};
use horizon_vita_core::cull::Open;
use horizon_vita_core::items::Stack;
use horizon_vita_core::math;
use horizon_vita_core::mesh::Models;
use horizon_vita_core::sim::Sim;
use horizon_vita_core::wares;

/// What a screen draws from.
#[derive(Clone, Copy)]
pub struct Room<'a> {
    pub sim: &'a Sim,
    pub blocks: &'a Blocks,
    pub models: &'a Models,
    pub world: &'a dyn World,
}
/// The game's own grey for writing on its screens.
pub const DARK: [u8; 4] = [64, 64, 64, 255];

/// A frame whose border keeps its width: `at` is its corner and size on the screen, `px` the pixels to one of its own.
pub fn frame(r: &mut Renderer, p: Patch, [x, y, w, h]: [f32; 4], border: f32, px: f32) {
    let b = border * px;
    let (u, v) = (border / p.2 as f32, border / p.3 as f32);
    let cols = [(x, b, 0.0, u), (x + b, w - 2.0 * b, u, 1.0 - u), (x + w - b, b, 1.0 - u, 1.0)];
    let rows = [(y, b, 0.0, v), (y + b, h - 2.0 * b, v, 1.0 - v), (y + h - b, b, 1.0 - v, 1.0)];
    for (y, h, v0, v1) in rows {
        for (x, w, u0, u1) in cols {
            r.part(x, y, w, h, p, [u0, v0, u1, v1]);
        }
    }
}

/// The player in a box of the screen, looking at `to`; `size` are pixels to a block, `px` those to one of the game's.
pub fn portrait(r: &mut Renderer, room: Room, [x0, y0, x1, y1]: [f32; 4], size: f32, to: [f32; 2], px: f32) {
    let p = &room.sim.player;
    let mut h = room.sim.human(1.0);
    let (tall, eye) = (p.pose.height(), p.pose.eye());
    let up = tall / 2.0 + 0.0625;
    let middle = [(x0 + x1) / 2.0, (y0 + y1) / 2.0 + (up - eye) * size];
    let [side, nod] = [0, 1].map(|i| ((middle[i] - to[i]) / px * 0.025).atan() * 20.0);
    (h.yaw, h.y_rot, h.x_rot) = (180.0 + side, side, if h.glides.is_some() { 0.0 } else { -nod });
    (h.dead, h.shakes) = (0.0, false);
    let mut moving = std::mem::take(&mut r.moving);
    let open = Open::default();
    Stage { mv: &mut moving, w: room.world, sim: room.sim, blocks: room.blocks, look: room.models, eye: [0.0; 3], part: 1.0, far: 16.0, light: &|_| [1.0; 3], tints: &|_| hud::TINTS, charts: &[], faces: 0.0, ahead: [0.0, 0.0, 1.0], yaw: 0.0, nod: 0.0, outside: true, simple: false, open: &open }.player(&h, [0.0; 3], [0.0; 3], [1.0; 3]);
    r.moving = moving;
    let (w, high) = (WIDTH as f32, HEIGHT as f32);
    r.stand(&math::chain(&[
        math::sized([2.0 / w, -2.0 / high, -1.0 / 1000.0]),
        math::moved([(x0 + x1) / 2.0 - w / 2.0, (y0 + y1) / 2.0 - high / 2.0, 0.0]),
        math::sized([size, size, -size]),
        math::moved([0.0, up, 0.0]),
        math::turned(2, 180.0),
        math::turned(0, nod),
    ]));
}

/// What works on the player, one under the other from a corner, in as much width as there is. What the finger is on is told.
pub fn ills(r: &mut Renderer, sim: &Sim, [x, y]: [f32; 2], px: f32, touch: Option<[f32; 2]>) -> Vec<(String, [u8; 4])> {
    let room = (WIDTH as f32 - x) / px;
    let all: Vec<_> = sim.ills.shown().collect();
    let Some(back) = art::named("gui/sprites/container/inventory/effect_background").filter(|_| !all.is_empty() && room >= 32.0) else { return Vec::new() };
    let widest = if room >= 120.0 { room - 7.0 } else { 32.0 };
    let step = if all.len() > 5 { (132 / (all.len() - 1)) as f32 } else { 33.0 };
    let mut told = Vec::new();
    for (i, e) in all.iter().enumerate() {
        let w = &wares::effects()[e.kind as usize];
        let y = y + i as f32 * step * px;
        let level = match e.amp { 0 | 10.. => String::new(), n => format!(" {}", ["II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"][n as usize - 1]) };
        let name = format!("{}{level}", hud::spelled(w.id));
        let left = e.ticks / 20;
        let time = if left >= 3600 { format!("{}:{:02}:{:02}", left / 3600, left / 60 % 60, left % 60) } else { format!("{:02}:{:02}", left / 60, left % 60) };
        let wide = widest.min(39.0 + width(&name, 1.0).max(width(&time, 1.0)));
        frame(r, back, [x, y, wide * px, 32.0 * px], 4.0, px);
        if wide > 39.0 {
            let fits: String = {
                let mut n = name.clone();
                while width(&n, 1.0) > wide - 39.0 && !n.is_empty() {
                    n.pop();
                }
                n
            };
            for (line, (text, color)) in [(fits, WHITE), (time.clone(), [127, 127, 127, 255])].into_iter().enumerate() {
                let (x, y) = (x + 32.0 * px, y + (7.0 + 9.0 * line as f32) * px);
                r.text(x + px, y + px, px, &text, [color[0] / 4, color[1] / 4, color[2] / 4, 255]);
                r.text(x, y, px, &text, color);
            }
        }
        if let Some(p) = art::named(&format!("mob_effect/{}", w.id)) {
            r.picture(x + 7.0 * px, y + 7.0 * px, 18.0 * px, 18.0 * px, p);
        }
        if touch.is_some_and(|t| (x..x + wide * px).contains(&t[0]) && (y..y + step.min(32.0) * px).contains(&t[1])) {
            told = vec![(name, WHITE), (time, GREY)];
        }
    }
    told
}

/// The light on the place the pointer is at: behind what lies there, and before it.
pub fn glow(r: &mut Renderer, x: f32, y: f32, px: f32, before: bool) {
    if let Some(p) = art::named(if before { "gui/sprites/container/slot_highlight_front" } else { "gui/sprites/container/slot_highlight_back" }) {
        r.picture(x - 4.0 * px, y - 4.0 * px, 24.0 * px, 24.0 * px, p);
    }
}

/// A note beside a place: its lines, and the little pictures of what is inside.
pub fn note(r: &mut Renderer, room: Room, lines: &[(String, [u8; 4])], inside: &[Stack], [x, y]: [f32; 2]) {
    if lines.is_empty() {
        return;
    }
    let wide = lines.iter().map(|l| width(&l.0, 2.0)).fold(0.0, f32::max) + 16.0;
    let wide = if inside.is_empty() { wide } else { wide.max(inside.len().min(6) as f32 * 36.0 + 12.0) };
    let high = lines.len() as f32 * 20.0 + 6.0 + inside.len().div_ceil(6) as f32 * 36.0;
    let x = x.min(WIDTH as f32 - wide - 4.0).max(4.0);
    let y = y.min(HEIGHT as f32 - high - 4.0).max(4.0);
    r.rect(x - 2.0, y - 2.0, wide + 4.0, high + 4.0, [40, 0, 127, 200]);
    r.rect(x, y, wide, high, [16, 0, 16, 245]);
    for (i, (l, c)) in lines.iter().enumerate() {
        r.text(x + 8.0, y + 5.0 + i as f32 * 20.0, 2.0, l, *c);
    }
    for (i, s) in inside.iter().enumerate() {
        item(r, x + 8.0 + (i % 6) as f32 * 36.0, y + lines.len() as f32 * 20.0 + 4.0 + (i / 6) as f32 * 36.0, 32.0, *s, room.sim, room.blocks, room.models);
    }
    r.settle();
}
/// What there is to say of a stack, and what it holds.
pub fn about(blocks: &Blocks, s: &Stack) -> (Vec<(String, [u8; 4])>, Vec<Stack>) {
    if s.empty() {
        return Default::default();
    }
    let mut lines = vec![(hud::called(blocks, s), hud::rarity(s))];
    lines.extend(hud::lore(s, blocks));
    let inside = if s.name().ends_with("bundle") { s.more.get().inside.iter().take(12).map(|i| i.1).collect() } else { Vec::new() };
    (lines, inside)
}
/// One of the game's pictures by its name, whole.
pub fn sprite(r: &mut Renderer, name: &str, x: f32, y: f32, px: f32) {
    if let Some(p) = art::named(name) {
        r.tinted(x, y, p.2 as f32 * px, p.3 as f32 * px, p, [255; 4]);
    }
}
