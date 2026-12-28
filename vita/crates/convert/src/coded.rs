//! Blocks that the game draws by code from the shapes it has for mobs: bells, shulker boxes, pots, heads, banners.
use crate::atlas::Texture;
use crate::java::{Properties, picture};
use horizon_vita_core::format::{Quad, UNITS};
use horizon_vita_core::looks::{COLORS, DYES};
use serde_json::Value;

type V = [f32; 3];
/// Three columns and a place.
#[derive(Clone, Copy)]
struct Turn([V; 3], V);
impl Turn {
    const NONE: Turn = Turn([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], [0.0; 3]);
    fn dir(&self, p: V) -> V {
        std::array::from_fn(|i| (0..3).map(|k| self.0[k][i] * p[k]).sum())
    }
    fn at(&self, p: V) -> V {
        let d = self.dir(p);
        std::array::from_fn(|i| d[i] + self.1[i])
    }
    /// This after `o`.
    fn then(&self, o: Turn) -> Turn {
        Turn(o.0.map(|c| self.dir(c)), self.at(o.1))
    }
    fn moved(p: V) -> Turn {
        Turn(Self::NONE.0, p)
    }
    fn sized(s: V) -> Turn {
        Turn([[s[0], 0.0, 0.0], [0.0, s[1], 0.0], [0.0, 0.0, s[2]]], [0.0; 3])
    }
    fn about(axis: usize, a: f32) -> Turn {
        let (s, c) = a.sin_cos();
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let mut m = Self::NONE.0;
        (m[u][u], m[u][v], m[v][u], m[v][v]) = (c, s, -s, c);
        Turn(m, [0.0; 3])
    }
}
fn chain(all: &[Turn]) -> Turn {
    all.iter().fold(Turn::NONE, |a, b| a.then(*b))
}

/// What a skin's picture is multiplied with.
type Hue = [u8; 3];
/// Makes the tile of a part of a skin: skin, its rectangle in pixels, and the hue.
pub type Cut<'a> = dyn FnMut(&str, [usize; 4], Hue) -> u16 + 'a;

/// A rectangle of a picture as a tile: as it is where it fits, else made smaller. What is left over repeats its edge.
pub fn cut(bytes: &[u8], [x, y, w, h]: [usize; 4], hue: Hue) -> Texture {
    let Some((wide, high, px)) = picture(bytes) else { return [[255, 0, 255, 255]; 256] };
    std::array::from_fn(|i| {
        let of = |n: usize, long: usize| if long <= 16 { n.min(long.max(1) - 1) } else { n * long / 16 };
        let p = px[(y + of(i / 16, h)).min(high - 1) * wide + (x + of(i % 16, w)).min(wide - 1)];
        [0, 1, 2, 3].map(|c| if c == 3 { p[3] } else { (p[c] as u32 * hue[c] as u32 / 255) as u8 })
    })
}

fn part(v: &Value, to: Turn, size: [f32; 2], skin: &str, hue: Hue, cut: &mut Cut, out: &mut Vec<Quad>) {
    let float = |v: &Value| v.as_f64().unwrap_or(0.0) as f32;
    let pose: [f32; 9] = std::array::from_fn(|i| float(&v["pose"][i]));
    let me = chain(&[to, Turn::moved([pose[0], pose[1], pose[2]]), Turn::about(2, pose[5]), Turn::about(1, pose[4]), Turn::about(0, pose[3]), Turn::sized([pose[6], pose[7], pose[8]])]);
    for (q, n) in v["polygons"].as_array().into_iter().flatten().zip(v["normals"].as_array().into_iter().flatten()) {
        let mut points: [(V, [f32; 2]); 4] = std::array::from_fn(|i| (me.at(std::array::from_fn(|k| float(&q[i][k]))), [float(&q[i][3]) * size[0], float(&q[i][4]) * size[1]]));
        let normal = me.dir(std::array::from_fn(|i| float(&n[i])));
        let p = points.map(|p| p.0);
        let edge = |a: usize, b: usize| -> V { std::array::from_fn(|i| p[b][i] - p[a][i]) };
        let (a, b) = (edge(0, 1), edge(1, 2));
        let cross = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        if (0..3).map(|i| cross[i] * normal[i]).sum::<f32>() < 0.0 {
            points.reverse();
        }
        let low: [f32; 2] = std::array::from_fn(|i| points.iter().map(|p| p.1[i]).fold(f32::MAX, f32::min));
        let high: [f32; 2] = std::array::from_fn(|i| points.iter().map(|p| p.1[i]).fold(0.0, f32::max));
        let (w, h) = ((high[0] - low[0]).round() as usize, (high[1] - low[1]).round() as usize);
        if w == 0 || h == 0 {
            continue;
        }
        let tile = cut(skin, [low[0].round() as usize, low[1].round() as usize, w, h], hue);
        let span = [w, h].map(|n| if n <= 16 { n as f32 * 8.0 } else { 128.0 });
        let l = normal.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
        let straight = (0..3).find(|&i| (normal[i] / l).abs() > 0.999);
        out.push(Quad {
            pos: points.map(|p| p.0.map(|v| (v / 16.0 * UNITS as f32).round().clamp(-512.0, 512.0) as i16)),
            uv: points.map(|p| std::array::from_fn(|i| ((p.1[i] - low[i]) / (high[i] - low[i]) * span[i]).round() as u8)),
            tile,
            cull: 6,
            dir: straight.map_or(6, |i| [4, 0, 2][i] + (normal[i] > 0.0) as u8),
            tint: 0,
            shade: straight.is_some() as u8,
        });
    }
    for c in v["children"].as_object().into_iter().flatten() {
        part(c.1, me, size, skin, hue, cut, out);
    }
}

/// How far a side is turned from the south, to the right.
fn yaw(facing: &str) -> f32 {
    ["south", "west", "north", "east"].iter().position(|f| *f == facing).unwrap_or(0) as f32 * 90.0
}

/// What code draws of a block, in 1/32 block; nothing for most.
pub fn quads(models: &Value, name: &str, p: &Properties, cut: &mut Cut) -> Vec<Quad> {
    let of = |k: &str| p.get(k).map(String::as_str);
    let facing = of("facing").unwrap_or("north");
    let deg = f32::to_radians;
    let mut out = Vec::new();
    let mut add = |model: &str, skin: &str, size: [f32; 2], to: Turn, hue: Hue| part(&models[format!("minecraft:{model}")], to, size, skin, hue, cut, &mut out);
    const PLAIN: Hue = [255; 3];
    let middle = |y: f32| Turn::moved([8.0, y, 8.0]);
    if name == "bell" {
        add("bell#main", "bell/bell_body", [32.0, 32.0], Turn::NONE, PLAIN);
    } else if name == "conduit" {
        add("conduit#shell", "conduit/base", [32.0, 16.0], middle(8.0), PLAIN);
    } else if name == "shulker_box" || name.ends_with("_shulker_box") {
        let skin = name.strip_suffix("_shulker_box").map_or("shulker/shulker".to_string(), |c| format!("shulker/shulker_{c}"));
        let q = deg(90.0);
        let turn = match of("facing").unwrap_or("up") {
            "down" => Turn::about(0, 2.0 * q),
            "north" => chain(&[Turn::about(0, q), Turn::about(2, 2.0 * q)]),
            "south" => Turn::about(0, q),
            "west" => chain(&[Turn::about(0, q), Turn::about(2, q)]),
            "east" => chain(&[Turn::about(0, q), Turn::about(2, -q)]),
            _ => Turn::NONE,
        };
        add("shulker_box#main", &skin, [64.0, 64.0], chain(&[middle(8.0), turn, Turn::sized([1.0, -1.0, -1.0]), Turn::moved([0.0, -16.0, 0.0])]), PLAIN);
    } else if name == "decorated_pot" {
        let to = chain(&[middle(0.0), Turn::about(1, deg(180.0 - yaw(facing))), Turn::moved([-8.0, 0.0, -8.0])]);
        add("decorated_pot_base#main", "decorated_pot/decorated_pot_base", [32.0, 32.0], to, PLAIN);
        add("decorated_pot_sides#main", "decorated_pot/decorated_pot_side", [16.0, 16.0], to, PLAIN);
    } else if name.ends_with("_banner") {
        let wall = name.ends_with("_wall_banner");
        let color = name.trim_end_matches("_banner").trim_end_matches("_wall");
        let dye = DYES[COLORS.iter().position(|c| *c == color).unwrap_or(0)];
        let turn = if wall { yaw(facing) } else { of("rotation").and_then(|r| r.parse::<f32>().ok()).unwrap_or(0.0) * 22.5 };
        let third = 2.0 / 3.0;
        let to = chain(&[middle(0.0), Turn::about(1, deg(-turn)), Turn::sized([third, -third, -third])]);
        let kind = if wall { "wall_banner" } else { "standing_banner" };
        add(&format!("{kind}#main"), "banner/banner_base", [64.0, 64.0], to, PLAIN);
        add(&format!("{kind}#flag"), "banner/base", [64.0, 64.0], to, [16, 8, 0].map(|s| (dye >> s) as u8));
    } else if name.ends_with("_skull") || name.ends_with("_head") && name != "piston_head" {
        let wall = name.contains("_wall_");
        let who = name.replace("_wall", "");
        let (model, skin, size) = match who.as_str() {
            "skeleton_skull" => ("skeleton_skull", "skeleton/skeleton", [64.0, 32.0]),
            "wither_skeleton_skull" => ("wither_skeleton_skull", "skeleton/wither_skeleton", [64.0, 32.0]),
            "zombie_head" => ("zombie_head", "zombie/zombie", [64.0, 64.0]),
            "creeper_head" => ("creeper_head", "creeper/creeper", [64.0, 32.0]),
            "piglin_head" => ("piglin_head", "piglin/piglin", [64.0, 64.0]),
            "dragon_head" => ("dragon_skull", "enderdragon/dragon", [256.0, 256.0]),
            _ => ("player_head", "player/wide/steve", [64.0, 64.0]),
        };
        let to = if wall {
            let step = match facing {
                "north" => [0.0, 4.0],
                "south" => [0.0, -4.0],
                "west" => [4.0, 0.0],
                _ => [-4.0, 0.0],
            };
            chain(&[Turn::moved([8.0 + step[0], 4.0, 8.0 + step[1]]), Turn::sized([-1.0, -1.0, 1.0]), Turn::about(1, deg(yaw(facing) + 180.0))])
        } else {
            let turn = of("rotation").and_then(|r| r.parse::<f32>().ok()).unwrap_or(0.0) * 22.5;
            chain(&[middle(0.0), Turn::sized([-1.0, -1.0, 1.0]), Turn::about(1, deg(turn))])
        };
        add(&format!("{model}#main"), skin, size, to, PLAIN);
    }
    out
}
