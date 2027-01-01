//! What stands, hangs, floats and rolls about besides mobs and blocks: boats and carts, stands, frames, paintings,
//! leads, hooks and lightning, and what is written on signs, laid on banners, lecterns, shelves and fires. After the
//! game's own renderers (`net.minecraft.client.renderer.entity`, `.blockentity`).
use crate::render::Moving;
use horizon_vita_core::effects as fx;
use horizon_vita_core::hand;
use horizon_vita_core::items;
use horizon_vita_core::person::{self, Human};
use horizon_vita_core::player::Pose;
use horizon_vita_core::spear;
use horizon_vita_core::art::{self, Patch, Picture};
use horizon_vita_core::blocks::{Blocks, World};
use horizon_vita_core::cull::Open;
use horizon_vita_core::font;
use horizon_vita_core::items::{Stack, Thing};
use horizon_vita_core::looks;
use horizon_vita_core::math::{self, Mat4, Vec3};
use horizon_vita_core::mesh::Models;
use horizon_vita_core::mobs::Species;
use horizon_vita_core::models::{self, Frame, Vertex};
use horizon_vita_core::pack::{View, Where};
use horizon_vita_core::random::Random;
use horizon_vita_core::sim::{Craft, Drop, Fitting, Fixture, Make, Map, Mark, Sim, Tie, What};

pub struct Stage<'a> {
    pub mv: &'a mut Moving,
    pub w: &'a dyn World,
    pub sim: &'a Sim,
    pub blocks: &'a Blocks,
    pub look: &'a Models,
    pub eye: [f64; 3],
    pub part: f32,
    /// How far one sees, blocks.
    pub far: f32,
    pub light: &'a dyn Fn([f64; 3]) -> Vec3,
    pub tints: &'a dyn Fn([f64; 3]) -> [Vec3; 4],
    /// Where on the art sheet each map lies.
    pub charts: &'a [(u32, Patch)],
    /// Which way what holds a compass looks, radians.
    pub faces: f32,
    /// Where the player looks, and whether what lies about is only pictures.
    pub ahead: Vec3,
    pub yaw: f32,
    pub nod: f32,
    /// One looks at the player from elsewhere.
    pub outside: bool,
    pub simple: bool,
    /// Where there is anything to be seen.
    pub open: &'a Open,
}
/// How many faces a frame has for the depth of what lies about: some twenty things.
const SOLID: usize = 900;
/// What the player looks like.
const SKIN: &str = "player/wide/steve";
/// The blocks a fitting is drawn on are only looked at so near.
const CLOSE: f32 = 32.0;

pub fn rgb(c: u32) -> Vec3 {
    [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0)
}
fn times(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] * b[i])
}
/// A flat piece in a frame's own plane, from its upper left to its lower right corner; `y` goes the way it goes there.
fn sheet(out: &mut Vec<Vertex>, f: &Frame, lo: [f32; 2], hi: [f32; 2], z: f32, uv: [[f32; 2]; 2], color: [u8; 4]) {
    let c = |x: f32, y: f32, u: f32, v: f32| Vertex { pos: f.apply([x, y, z]), uv: [u, v], color };
    out.extend([c(lo[0], lo[1], uv[0][0], uv[0][1]), c(lo[0], hi[1], uv[0][0], uv[1][1]), c(hi[0], hi[1], uv[1][0], uv[1][1]), c(hi[0], lo[1], uv[1][0], uv[0][1])]);
}
fn whole(p: Patch) -> [[f32; 2]; 2] {
    [p.uv(0.0, 0.0), p.uv(1.0, 1.0)]
}

/// A banner's patterns, from both sides of its cloth.
fn patterns(out: &mut Vec<Vertex>, layers: &[(u8, u8)], g: &Frame, light: Vec3) {
    for (i, (pattern, color)) in layers.iter().enumerate() {
        let list = &horizon_vita_core::wares::lists().patterns;
        let Some(p) = list.get(*pattern as usize).and_then(|n| art::named(&format!("entity/banner/{n}"))) else { continue };
        let color = models::tinted(times(light, looks::dye(*color)), 0.95, 255);
        let lift = 0.02 + i as f32 * 0.02;
        let at = |x: f32, y: f32| [(p.0 as f32 + x) / art::size()[0] as f32, (p.1 as f32 + y) / art::size()[1] as f32];
        sheet(out, g, [-10.0, 0.0], [10.0, 40.0], -2.0 - lift, [at(1.02, 1.02), at(20.98, 40.98)], color);
        sheet(out, g, [10.0, 0.0], [-10.0, 40.0], -1.0 + lift, [at(22.02, 1.02), at(41.98, 40.98)], color);
    }
}
/// The same for a banner that is held or lies about, `f` being where its block is.
pub fn held_banner(out: &mut Vec<Vertex>, s: &Stack, f: &Frame, light: Vec3) {
    let k = 1.0 / 24.0;
    patterns(out, &s.more.get().layers, &f.shift([0.0, -0.5, 0.0]).sized([k, -k, -k]).shift([0.0, -44.0, 0.0]), light);
}

/// A map in a frame of 128 to a side with y down: the paper, the land and the signs. `paper`: with the edge
/// around it, as in the hand.
pub fn chart(out: &mut Vec<Vertex>, f: &Frame, map: Option<Patch>, marks: &[Mark], light: Vec3, paper: bool) {
    let color = |c: Vec3| models::tinted(c, 1.0, 255);
    if paper && let Some(p) = art::named("map/map_background") {
        sheet(out, f, [-7.0, -7.0], [135.0, 135.0], 0.0, whole(p), color(light));
    }
    if let Some(p) = map {
        sheet(out, f, [0.0, 0.0], [128.0, 128.0], -0.2, whole(p), color(light));
    }
    for (i, m) in marks.iter().enumerate() {
        let Some(p) = art::named(&format!("map/decorations/{}", m.kind)) else { continue };
        let a = m.turn as f32 * std::f32::consts::TAU / 16.0;
        let (sin, cos) = a.sin_cos();
        let at = [m.at[0] as f32 / 2.0 + 64.0, m.at[1] as f32 / 2.0 + 64.0];
        let z = -0.4 - i as f32 * 0.02;
        // Its own middle lies half a place off.
        let corner = |x: f32, y: f32, u: f32, v: f32| {
            let (x, y) = (x * 4.0 - 0.5, y * 4.0 + 0.5);
            Vertex { pos: f.apply([at[0] + x * cos - y * sin, at[1] + x * sin + y * cos, z]), uv: p.uv(u, v), color: color(light) }
        };
        // `MapRenderer`: a mark's top is down on the map until it is turned, for nought is south.
        out.extend([corner(-1.0, -1.0, 0.0, 1.0), corner(-1.0, 1.0, 0.0, 0.0), corner(1.0, 1.0, 1.0, 0.0), corner(1.0, -1.0, 1.0, 1.0)]);
    }
}

impl Stage<'_> {
    fn from_eye(&self, last: [f64; 3], at: [f64; 3]) -> Vec3 {
        std::array::from_fn(|i| (last[i] + (at[i] - last[i]) * self.part as f64 - self.eye[i]) as f32)
    }
    fn near(&self, at: Vec3, reach: f32) -> bool {
        math::dot(at, at) < reach * reach
    }
    /// The same for what is `size` large, if it is not shut away.
    fn shows(&self, at: Vec3, reach: f32, size: f64) -> bool {
        self.near(at, reach) && self.open.near(std::array::from_fn(|i| self.eye[i] + at[i] as f64), size)
    }
    /// A block of a name, small or whole, around the middle of a frame.
    fn block(&mut self, state: &str, f: &Frame, at: [f64; 3], light: Vec3) {
        if let Some(id) = self.blocks.state(state) {
            let (look, tints) = (self.look, (self.tints)(at));
            models::block(&mut self.mv.atlas, &look.states[id as usize].quads, |t, uv| look.uv(t, uv).map(|v| v as f32 / 65535.0), tints, f, light);
        }
    }
    /// A thing around the middle of a frame, upright there and facing its +z. Flat ones have depth where they are near.
    pub fn thing(&mut self, s: &Stack, f: &Frame, at: [f64; 3], light: Vec3, near: bool, place: Where) {
        self.thing_as(s, f, at, light, near, place, Default::default());
    }
    #[allow(clippy::too_many_arguments)]
    fn thing_as(&mut self, s: &Stack, f: &Frame, at: [f64; 3], light: Vec3, near: bool, place: Where, state: art::State) {
        let block = self.blocks.get(if Thing::of(s.item).is_some() { 0 } else { s.item }).block;
        let state = art::State { dial: self.sim.dial(s, Some((at, self.faces))), ..state };
        let l = art::layers(s, block, state);
        let light = if l.foil { times(light, [1.05, 0.9, 1.25]) } else { light };
        if l.first().is_none() {
            let v = View::of(block, place, true).all();
            let f = f.then(&v);
            let (look, tints, id) = (self.look, (self.tints)(at), self.blocks.shown(s.item));
            models::block(&mut self.mv.atlas, &look.states[id as usize].quads, |t, uv| look.uv(t, uv).map(|v| v as f32 / 65535.0), tints, &f, light);
            held_banner(&mut self.mv.art, s, &f, light);
            return;
        }
        for (i, (p, c)) in l.iter().enumerate() {
            let light = times(light, rgb(c));
            if near && i == 0 {
                models::solid(&mut self.mv.art, p, f, light);
                continue;
            }
            // From both sides, each layer a hair before the last.
            let color = models::tinted(light, 1.0, 255);
            let z = 1.0 / 32.0 + i as f32 * 0.002;
            for (z, uv) in [(z, [p.uv(0.0, 0.0), p.uv(1.0, 1.0)]), (-z, [p.uv(0.0, 0.0), p.uv(1.0, 1.0)])] {
                sheet(&mut self.mv.art, f, [-0.5, 0.5], [0.5, -0.5], z, uv, color);
            }
        }
    }

    /// `ItemEntityRenderer`: all that lies about, the nearest first. Only those have depth, as many as [`SOLID`] allows;
    /// of the others one sees the picture, which turns all the same.
    fn lying(&mut self) {
        let sim = self.sim;
        // `shouldRenderAtSqrDistance`: sixty-four times its size, more with a wide view.
        let far = 16.0 * (self.far / 128.0).clamp(1.0, 2.5);
        let mut all: Vec<(f32, Vec3, &Drop, i32)> = Vec::with_capacity(sim.drops.len() + sim.picked_up.len());
        for d in &sim.drops {
            let at = self.from_eye(d.last, d.at);
            if self.shows(at, far, 0.6) && math::dot(at, self.ahead) > -0.5 {
                all.push((math::dot(at, at), at, d, 0));
            }
        }
        // `ItemPickupParticle`: it flies to the player in three ticks.
        for (d, since) in &sim.picked_up {
            let k = ((*since as f32 + self.part) / 3.0).min(1.0).powi(2) as f64;
            let e = sim.player.eye(self.part);
            let feet = [e[0], e[1] - 0.81, e[2]];
            let at: Vec3 = std::array::from_fn(|i| (d.at[i] + (feet[i] - d.at[i]) * k - self.eye[i]) as f32);
            all.push((0.0, at, d, 1));
        }
        all.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut left = SOLID;
        for (far, mut at, d, taken) in all {
            let (item, age) = (d.stack.item, d.ticks as f32 + self.part);
            let block = self.blocks.get(if Thing::of(item).is_some() { 0 } else { item }).block;
            self.faces = std::f32::consts::PI - d.spin(0.0);
            let layers = art::layers(&d.stack, block, art::State { dial: sim.dial(&d.stack, Some((d.at, self.faces))), ..Default::default() });
            let flat = layers.first().is_some();
            let view = match Thing::of(item) {
                Some(t) => View::of(t.name(), Where::Ground, false),
                None => View::of(block, Where::Ground, !flat),
            };
            if taken == 0 {
                at[1] += (age / 10.0 + d.phase).sin() * 0.1 + 0.1;
            }
            at[1] += view.at[1] / 16.0 + if flat { 0.1875 } else { 0.0 };
            let light = (self.light)(d.at);
            let light = if layers.foil { times(light, [1.05, 0.9, 1.25]) } else { light };
            // `ItemClusterRenderState.getRenderedAmount`: a few stand for the stack.
            let copies = match d.stack.count { 0..=1 => 1, 2..=16 => 2, 17..=32 => 3, 33..=48 => 4, _ => 5 };
            let mut random = Random::new(item as u64 + d.stack.worn as u64);
            let mut off = || (random.float() * 2.0 - 1.0) * 0.15;
            let f = Frame::EYE.at(at, [0.0, -d.spin(self.part), 0.0], 1.0);
            if !flat {
                let (look, tints) = (self.look, (self.tints)(d.at));
                let quads = &look.states[self.blocks.shown(item) as usize].quads;
                for i in 0..copies {
                    let g = if i == 0 { f.sized([view.size; 3]) } else { f.shift([off(), off(), off()]).sized([view.size; 3]) };
                    models::block(&mut self.mv.atlas, quads, |t, uv| look.uv(t, uv).map(|v| v as f32 / 65535.0), tints, &g, light);
                    if block.ends_with("_banner") {
                        held_banner(&mut self.mv.art, &d.stack, &g, light);
                    }
                }
                continue;
            }
            const APART: f32 = 1.5 / 32.0;
            for i in 0..copies {
                let z = APART * (i as f32 - (copies - 1) as f32 / 2.0);
                let by = if i == 0 { [0.0, 0.0, z] } else { [off() / 2.0, off() / 2.0, z] };
                let g = f.shift(by).sized([0.5; 3]);
                for (n, (p, c)) in layers.iter().enumerate() {
                    let light = models::mixed(light, c);
                    if n == 0 && !self.simple && left > 0 && far < 100.0 {
                        left = left.saturating_sub(models::solid(&mut self.mv.art, p, &g, light));
                        continue;
                    }
                    let color = models::tinted(light, 1.0, 255);
                    if self.simple {
                        // As the game once drew them without fancy graphics: a picture that looks at the player.
                        let (sin, cos) = self.yaw.sin_cos();
                        let near = z + n as f32 * 2e-3;
                        let place = [at[0] - cos * by[0] + sin * near, at[1] + by[1], at[2] - sin * by[0] - cos * near];
                        models::card(&mut self.mv.art, models::facing(place, self.yaw, 0.0, 0.5), p, color);
                    } else {
                        let up = 1.0 / 32.0 + n as f32 * 0.002;
                        if n > 0 {
                            sheet(&mut self.mv.art, &g, [-0.5, 0.5], [0.5, -0.5], -up, [p.uv(0.0, 0.0), p.uv(1.0, 1.0)], color);
                        }
                        sheet(&mut self.mv.art, &g, [-0.5, 0.5], [0.5, -0.5], up, [p.uv(0.0, 0.0), p.uv(1.0, 1.0)], color);
                    }
                }
            }
        }
    }

    pub fn all(&mut self) {
        let sim = self.sim;
        self.lying();
        for c in &sim.crafts {
            let at = self.from_eye(c.last, c.at);
            if self.shows(at, self.far.min(112.0), 2.0) {
                self.craft(c, at);
            }
        }
        for f in &sim.fixtures {
            let at = self.from_eye(f.at, f.at);
            if self.shows(at, self.far.min(64.0), 2.5) {
                self.fixture(f, at);
            }
        }
        for (p, f) in &sim.fittings {
            let at: Vec3 = std::array::from_fn(|i| (p[i] as f64 + 0.5 - self.eye[i]) as f32);
            if self.shows(at, CLOSE, 1.5) {
                self.fitting(*p, f, at);
            }
        }
        self.leads();
        self.hook();
        self.bolts();
    }

    /// The player himself, his feet at `feet`, with what he wears and holds.
    pub fn player(&mut self, h: &Human, feet: Vec3, spot: [f64; 3], light: Vec3) {
        let sim = self.sim;
        let ground = person::stance(h, feet);
        let light = if sim.hurt > 0 || h.dead > 0.0 { [light[0].max(0.3), light[1] * 0.45, light[2] * 0.45] } else { light };
        let gear = &sim.inventory.armor;
        // `LivingEntityRenderer.getRenderType`: of somebody invisible one sees only what he wears and holds.
        let limbs = if sim.ills.has(fx::INVISIBLE) {
            models::person(&mut Vec::new(), SKIN, h, &ground, light)
        } else {
            models::person(&mut self.mv.art, SKIN, h, &ground, light)
        };
        let Some([head, right, left]) = limbs else { return };
        let out = &mut self.mv.art;
        for (i, s) in gear.iter().enumerate().filter(|s| !s.1.empty()) {
            let mut wears = [0; 4];
            wears[i] = looks::made_of(s);
            let more = s.more.get();
            let mut piece = String::new();
            looks::mail("player", wears, false, &mut |model, skin, color| {
                let color = if skin.ends_with("/leather") && more.color != 0 { rgb(more.color) } else { color };
                models::thing(out, model, skin, &ground, times(light, color), |p| person::pose(p, h));
                piece = model.into();
            });
            // `trims/entity`: a pattern in the colour of its metal.
            if let Some((metal, pattern)) = more.trim.filter(|_| !piece.is_empty()) {
                let l = horizon_vita_core::wares::lists();
                let (metal, pattern) = (l.materials.get(metal as usize).map_or("", String::as_str), l.trims.get(pattern as usize).map_or("", String::as_str));
                if let Some(p) = art::named(&format!("trims/entity/{}/{pattern}", if i == 2 { "humanoid_leggings" } else { "humanoid" })) {
                    models::overlaid(out, &piece, p, &ground, times(light, rgb(art::metal_color(metal))), |p| person::pose(p, h));
                }
            }
        }
        if gear[1].name() == "elytra" {
            models::thing(out, "elytra#main", "equipment/wings/elytra", &ground.shift([0.0, 0.0, 2.0]), light, |p| person::wings(p, h));
        }
        // `CustomHeadLayer`: heads and pumpkins sit on it as blocks.
        if !gear[0].empty() && Thing::of(gear[0].item).is_none() {
            let f = head.shift([0.0, -4.0, 0.0]).turned(1, 180.0).sized([10.0, -10.0, -10.0]);
            self.solid_thing(&gear[0], &f, spot, light);
        }
        let hands = [sim.inventory.slots[sim.inventory.held], sim.inventory.off];
        for (i, (s, arm)) in hands.into_iter().zip([right, left]).enumerate().filter(|h| !h.1.0.empty()) {
            self.in_hand(&s, &arm, i == 1, h, spot, light);
        }
    }
    /// A block in its own size, as no place has it turned.
    fn solid_thing(&mut self, s: &Stack, f: &Frame, at: [f64; 3], light: Vec3) {
        let (look, tints, id) = (self.look, (self.tints)(at), self.blocks.shown(s.item));
        models::block(&mut self.mv.atlas, &look.states[id as usize].quads, |t, uv| look.uv(t, uv).map(|v| v as f32 / 65535.0), tints, f, light);
    }
    /// `ItemInHandLayer`: from the arm's sixteenths to the place of what is in the hand.
    fn in_hand(&mut self, s: &Stack, arm: &Frame, left: bool, h: &Human, at: [f64; 3], light: Vec3) {
        let mut f = arm.turned(0, -90.0).turned(1, 180.0).shift([if left { -1.0 } else { 1.0 }, 2.0, -10.0]).sized([16.0; 3]);
        if h.swing > 0.0 && h.jabs && !left {
            f = f.then(&spear::stabbed(h.swing));
        }
        let uses = h.uses == Some(left as usize) && h.ticks > 0.0;
        if let Some(k) = h.spear.filter(|_| uses) {
            f = f.then(&spear::levelled(k, h.ticks, h.met, left));
        }
        let name = s.name();
        match name {
            "shield" => return models::thing(&mut self.mv.art, "shield#main", "shield/shield_base_nopattern", &f.then(&hand::shield_afar(left, uses)), light, |_| {}),
            "trident" => return models::thing(&mut self.mv.art, "trident#main", "trident/trident", &f.then(&hand::trident_afar(left, uses)), light, |_| {}),
            _ => {}
        }
        if let Some(p) = name.ends_with("_spear").then(|| art::named(&format!("item/{name}_in_hand"))).flatten() {
            _ = models::solid(&mut self.mv.art, p, &f.then(&hand::spear_afar()), light);
            return;
        }
        let place = if left { Where::ThirdLeft } else { Where::Third };
        let state = art::State { drawn: if uses { h.ticks as i32 } else { 0 }, cast: name == "fishing_rod" && self.sim.hook.is_some(), ..Default::default() };
        // What has a shape of its own is laid by `thing` itself.
        let flat = Thing::of(s.item).is_some() || art::flat(self.blocks.get(s.item).block).is_some();
        let f = if flat { f.then(&View::of(&items::name(self.blocks, s.item), place, false).all()) } else { f };
        self.thing_as(s, &f, at, light, true, place, state);
    }

    fn craft(&mut self, c: &Craft, at: Vec3) {
        let turn = c.last_yaw + wrap(c.yaw - c.last_yaw) * self.part;
        let light = (self.light)([c.at[0], c.at[1] + 0.3, c.at[2]]);
        let feet = Frame(Frame::EYE.0, at);
        if c.make() == Make::Cushion {
            let skin = format!("cushion/{}", c.name);
            let f = feet.turned(1, 180.0 - turn.to_degrees()).turned(0, 180.0).shift([0.0, -0.25, 0.0]).sized([1.0 / 16.0; 3]);
            models::thing(&mut self.mv.art, "cushion#main", &skin, &f, light, |_| {});
            return;
        }
        if c.make() == Make::Crystal {
            let f = feet.sized([2.0; 3]).shift([0.0, -0.5, 0.0]).sized([1.0 / 16.0; 3]);
            let time = c.age as f32 + self.part;
            models::thing(&mut self.mv.art, "end_crystal#main", "end_crystal/end_crystal", &f, light, |p| models::crystal(p, time));
            return;
        }
        let hurt = c.hurt as f32 - self.part;
        let shake = if hurt > 0.0 { hurt.sin() * hurt * (c.damage - self.part).max(0.0) / 10.0 * c.side } else { 0.0 };
        let f = Frame(Frame::EYE.0, [at[0], at[1] + 0.375, at[2]]).turned(1, 180.0 - turn.to_degrees());
        if c.make() == Make::Boat {
            let f = f.turned(0, shake).sized([-1.0, -1.0, 1.0]).turned(1, 90.0).sized([1.0 / 16.0; 3]);
            let chest = c.places() > 0;
            let wood = c.name.trim_end_matches("_chest_boat").trim_end_matches("_chest_raft").trim_end_matches("_boat").trim_end_matches("_raft");
            let skin = format!("{}/{wood}", if chest { "chest_boat" } else { "boat" });
            let oars = c.oars;
            models::thing(&mut self.mv.art, &format!("{skin}#main"), &skin, &f, light, |p| models::oars(p, oars));
            // `BoatModel.createWaterPatch`: a lid that no water is seen through. Rafts have no inside.
            if !c.name.starts_with("bamboo") && !c.under_water() {
                let uv = art::picture(Picture::White).uv(0.5, 0.5);
                self.mv.lids.extend([[-14.0, -8.0], [-14.0, 8.0], [14.0, 8.0], [14.0, -8.0]].map(|[x, z]| Vertex { pos: f.apply([x, -3.0, z]), uv, color: [255; 4] }));
            }
            return;
        }
        let tilt = c.last_pitch + (c.pitch - c.last_pitch) * self.part;
        let f = f.turned(2, -tilt.to_degrees()).turned(0, shake);
        let (block, up) = match c.name {
            "chest_minecart" => ("chest[facing=north,type=single,waterlogged=false]", 8.0),
            "furnace_minecart" => (if c.fuel > 0 { "furnace[facing=north,lit=true]" } else { "furnace[facing=north,lit=false]" }, 6.0),
            "hopper_minecart" => ("hopper[enabled=true,facing=down]", 1.0),
            "tnt_minecart" => ("tnt[unstable=false]", 6.0),
            _ => ("", 0.0),
        };
        if !block.is_empty() {
            let mut size = 0.75;
            let mut light = light;
            // `TntMinecartRenderer`: it swells and blinks at the end.
            if c.fuse >= 0 {
                let left = c.fuse as f32 - self.part + 1.0;
                size *= 1.0 + (1.0 - left / 10.0).clamp(0.0, 1.0).powi(4) * 0.3;
                if c.fuse / 5 % 2 == 0 {
                    light = [2.5; 3];
                }
            }
            let g = f.sized([size; 3]).shift([-0.5, (up - 8.0) / 16.0, 0.5]).turned(1, 90.0).shift([0.5; 3]);
            self.block(block, &g, c.at, light);
        }
        models::thing(&mut self.mv.art, "minecart#main", "minecart/minecart", &f.sized([-1.0 / 16.0, -1.0 / 16.0, 1.0 / 16.0]), light, |_| {});
    }

    fn fixture(&mut self, f: &Fixture, at: Vec3) {
        let light = (self.light)(f.at);
        let close = self.near(at, 12.0);
        match &f.what {
            What::Stand(gear) => {
                let since = self.sim.ticks.wrapping_sub(f.struck) as f32 + self.part;
                let wiggle = if f.struck > 0 && since < 5.0 { (since / 1.5 * std::f32::consts::PI).sin() * 3.0 } else { 0.0 };
                let ground = models::stood(at, f.yaw - wiggle);
                let out = &mut self.mv.art;
                models::thing(out, "armor_stand#main", "armorstand/armorstand", &ground, light, |p| {
                    models::stand(p);
                    p.get("left_arm")[6] = 0.0;
                    p.get("right_arm")[6] = 0.0;
                });
                let mut wears = [0; 4];
                for (i, s) in gear.iter().enumerate().filter(|s| !s.1.empty()) {
                    wears[i] = looks::made_of(s);
                }
                let dyed = gear.each_ref().map(|s| s.more.get().color);
                let mut piece = 0;
                looks::mail("armor_stand", wears, false, &mut |model, skin, color| {
                    piece = ["helmet", "chestplate", "leggings", "boots"].iter().position(|p| model.ends_with(p)).unwrap_or(piece);
                    let color = if skin.ends_with("/leather") && dyed[piece] != 0 { rgb(dyed[piece]) } else { color };
                    models::thing(out, model, skin, &ground, times(light, color), models::stand);
                });
                if gear[1].name() == "elytra" {
                    models::thing(out, "elytra#main", "equipment/wings/elytra", &ground.shift([0.0, 0.0, 2.0]), light, |p| {
                        for (part, k) in [("left_wing", 1.0f32), ("right_wing", -1.0)] {
                            let w = p.get(part);
                            (w[3], w[4], w[5]) = (0.261_799_4, 0.0, -0.261_799_4 * k);
                        }
                    });
                }
                // Heads and pumpkins sit on its neck as blocks.
                if !gear[0].empty() && Thing::of(gear[0].item).is_none() {
                    let f = Frame(Frame::EYE.0, [at[0], at[1] + 1.5 + 0.22, at[2]]).turned(1, 180.0 - f.yaw).sized([0.625; 3]);
                    self.thing(&gear[0], &f, [0.0; 3], light, true, Where::Screen);
                }
            }
            What::Painting(n) => {
                let Some(p) = horizon_vita_core::wares::lists().paintings.get(*n as usize) else { return };
                let (Some(front), Some(back)) = (art::named(&format!("painting/{}", p.name)), art::named("painting/back")) else { return };
                let space = Frame(Frame::EYE.0, at).turned(1, 180.0 - FACES[f.face]);
                let (w, h) = (p.wide as f32, p.high as f32);
                // Every block of it has the light it hangs in.
                let left = horizon_vita_core::sim::left_of(f.face);
                for (x, y) in (0..p.wide).flat_map(|x| (0..p.high).map(move |y| (x as f32, y as f32))) {
                    let lo = [w / 2.0 - x, h / 2.0 - y];
                    let mid: [f64; 3] = std::array::from_fn(|i| f.at[i] + left[i] as f64 * -(lo[0] - 0.5) as f64 + if i == 1 { (lo[1] - 0.5) as f64 } else { 0.0 });
                    let color = models::tinted((self.light)(mid), 0.95, 255);
                    let uv = [front.uv(x / w, y / h), front.uv((x + 1.0) / w, (y + 1.0) / h)];
                    sheet(&mut self.mv.art, &space, [lo[0], lo[1]], [lo[0] - 1.0, lo[1] - 1.0], -1.0 / 32.0, uv, color);
                }
                let color = models::tinted(light, 0.8, 255);
                let (a, b) = ([w / 2.0, h / 2.0], 1.0 / 32.0);
                let edge = [back.uv(0.0, 0.0), back.uv(1.0, 1.0 / 16.0)];
                let mut rim = |c: [Vec3; 4]| {
                    let uv = [[edge[0][0], edge[0][1]], [edge[0][0], edge[1][1]], [edge[1][0], edge[1][1]], [edge[1][0], edge[0][1]]];
                    self.mv.art.extend((0..4).map(|i| Vertex { pos: space.apply(c[i]), uv: uv[i], color }));
                };
                rim([[-a[0], a[1], b], [-a[0], a[1], -b], [a[0], a[1], -b], [a[0], a[1], b]]);
                rim([[-a[0], -a[1], b], [-a[0], -a[1], -b], [a[0], -a[1], -b], [a[0], -a[1], b]]);
                rim([[-a[0], -a[1], b], [-a[0], -a[1], -b], [-a[0], a[1], -b], [-a[0], a[1], b]]);
                rim([[a[0], -a[1], b], [a[0], -a[1], -b], [a[0], a[1], -b], [a[0], a[1], b]]);
            }
            What::Frame(glow, item, turn) => {
                let space = Frame(Frame::EYE.0, at);
                // Its +z is the wall behind.
                let space = match f.face {
                    0 => space.turned(0, 90.0).turned(1, 180.0),
                    1 => space.turned(0, -90.0).turned(1, 180.0),
                    n => space.turned(1, 180.0 - FACES[n]),
                };
                // `ItemFrame.getVisualRotationYInDegrees`.
                self.faces = (match f.face { 0 => 0.0, 1 => 180.0, n => 180.0 + FACES[n] } + *turn as f32 * 45.0).to_radians();
                let map = self.sim.map_of(item);
                let r = if map.is_some() { 0.5 } else { 0.375 };
                let color = models::tinted(light, 0.95, 255);
                if let (Some(wood), Some(back)) = (art::named("block/birch_planks"), art::named(if *glow { "block/glow_item_frame" } else { "block/item_frame" })) {
                    let edge = 1.0 / 16.0;
                    let at = |v: f32| v * 0.5 + 0.5;
                    let mut bar = |lo: [f32; 2], hi: [f32; 2]| {
                        let uv = [wood.uv(at(lo[0] * 2.0), at(-lo[1] * 2.0)), wood.uv(at(hi[0] * 2.0), at(-hi[1] * 2.0))];
                        sheet(&mut self.mv.art, &space, lo, hi, -1.0 / 32.0, uv, color);
                    };
                    bar([-r, r], [r, r - edge]);
                    bar([-r, edge - r], [r, -r]);
                    bar([-r, r - edge], [edge - r, edge - r]);
                    bar([r - edge, r - edge], [r, edge - r]);
                    let i = r - edge;
                    sheet(&mut self.mv.art, &space, [-i, i], [i, -i], -0.001, [back.uv(at(-i * 2.0), at(-i * 2.0)), back.uv(at(i * 2.0), at(i * 2.0))], color);
                    // Its rim, for whoever looks from the side.
                    let dark = models::tinted(light, 0.75, 255);
                    let uv = whole(Patch(wood.0, wood.1, 16, 1));
                    for (a, b) in [([-r, r], [r, r]), ([r, r], [r, -r]), ([r, -r], [-r, -r]), ([-r, -r], [-r, r])] {
                        let c = [(a, 1.0), (a, -1.0), (b, -1.0), (b, 1.0)].map(|(p, z): ([f32; 2], f32)| space.apply([p[0], p[1], z / 32.0]));
                        self.mv.art.extend((0..4).map(|k| Vertex { pos: c[k], uv: [uv[k / 2][0], uv[(k % 3 > 0) as usize][1]], color: dark }));
                    }
                }
                let light = if *glow { [1.0; 3] } else { light };
                if let Some(id) = map {
                    let place = self.charts.iter().find(|c| c.0 == id).map(|c| c.1);
                    let g = space.shift([0.0, 0.0, -1.0 / 32.0]).turned(2, *turn as f32 % 4.0 * 90.0).turned(2, 180.0).sized([1.0 / 128.0; 3]).shift([-64.0, -64.0, -1.0]);
                    let marks = if close { self.sim.marks(id) } else { Vec::new() };
                    let marks: Vec<Mark> = marks.into_iter().filter(|m| m.kind != "player" && m.kind != "player_off_map" && m.kind != "player_off_limits").collect();
                    chart(&mut self.mv.art, &g, place, &marks, light, false);
                } else if !item.empty() {
                    let g = space.shift([0.0, 0.0, -1.0 / 32.0]).turned(2, *turn as f32 * 45.0).turned(1, 180.0);
                    // Blocks are half as large there (`display.fixed`), twice what they are on the ground.
                    let solid = Thing::of(item.item).is_none() && art::flat(self.blocks.get(item.item).block).is_none();
                    let g = if solid { g.shift([0.0, -3.0 / 16.0, 0.0]) } else { g.sized([0.5; 3]) };
                    self.thing(item, &g, f.at, light, close, Where::Ground);
                }
            }
        }
    }

    /// What lies on, hangs from or is written on a block.
    fn fitting(&mut self, p: [i32; 3], f: &Fitting, at: Vec3) {
        let Some(id) = self.w.block(p[0], p[1], p[2]) else { return };
        let block = self.blocks.get(id).block;
        let property = |k: &str| self.blocks.property(id, k);
        let mid = p.map(|v| v as f64 + 0.5);
        // Degrees as the game counts them: south is none, west a quarter.
        let facing = property("facing").map_or(0.0, |s| match s { "west" => 90.0, "north" => 180.0, "east" => 270.0, _ => 0.0 });
        let turned = property("rotation").and_then(|r| r.parse::<f32>().ok()).map_or(facing, |r| r * 22.5);
        let base = Frame(Frame::EYE.0, at);
        if block.ends_with("_sign") {
            if !self.near(at, 24.0) {
                return;
            }
            let light = (self.light)(mid);
            let hangs = block.ends_with("_hanging_sign");
            for side in 0..2 {
                if f.text[side].iter().all(String::is_empty) {
                    continue;
                }
                let g = if hangs {
                    base.shift([0.0, 0.4375, 0.0]).turned(1, -turned).shift([0.0, -0.3125, 0.0])
                } else {
                    let g = base.turned(1, -turned);
                    if block.ends_with("_wall_sign") { g.shift([0.0, -0.3125, -0.4375]) } else { g }
                };
                let g = if side == 1 { g.turned(1, 180.0) } else { g };
                let (g, line, k) = if hangs { (g.shift([0.0, -0.32, 0.073]), 9.0, 0.014_062_5) } else { (g.shift([0.0, 0.333_333_34, 0.046_666_667]), 10.0, 0.010_416_667) };
                let g = g.sized([k, -k, k]);
                let ink = rgb(Sim::ink(f, side));
                let color = models::tinted(if f.glow[side] { ink } else { times(light, ink) }, 1.0, 255);
                for (i, l) in f.text[side].iter().enumerate() {
                    words(&mut self.mv.art, &g, l, i as f32 * line - line * 2.0, color);
                }
            }
        } else if block.ends_with("_banner") {
            let light = (self.light)(mid);
            let wall = block.ends_with("_wall_banner");
            let g = base.shift([0.0, -0.5, 0.0]).turned(1, -turned).sized([2.0 / 3.0 / 16.0, -2.0 / 3.0 / 16.0, -2.0 / 3.0 / 16.0]);
            // It hangs and stirs a little (`BannerFlagModel`).
            let t = ((p[0] * 7 + p[1] * 9 + p[2] * 13) as i64 + self.sim.ticks as i64).rem_euclid(100) as f32 + self.part;
            let sway = (-0.0125 + 0.01 * (std::f32::consts::TAU * t / 100.0).cos()) * std::f32::consts::PI;
            let g = g.shift(if wall { [0.0, -20.5, 10.5] } else { [0.0, -44.0, 0.0] }).turned(0, sway.to_degrees());
            patterns(&mut self.mv.art, &f.more.get().layers, &g, light);
        } else if block == "lectern" && !f.item.empty() {
            let g = base.shift([0.0, 0.5625, 0.0]).turned(1, -(facing + 90.0)).turned(2, 67.5).shift([0.0, -0.125, 0.0]).sized([1.0 / 16.0; 3]);
            models::thing(&mut self.mv.art, "book#main", "enchantment/enchanting_table_book", &g, (self.light)([mid[0], mid[1] + 1.0, mid[2]]), |p| models::book(p, 1.2, [0.1, 0.9]));
        } else if block == "enchanting_table" {
            // It opens and turns to whoever comes near.
            let me = self.sim.player.pos;
            let d = [me[0] - mid[0], me[2] - mid[2]];
            let far = d[0].hypot(d[1]).hypot(me[1] - mid[1]);
            let open = (1.0 - ((far as f32 - 2.0) / 1.5).clamp(0.0, 1.0)) * 1.2;
            let time = self.sim.ticks as f32 + self.part;
            let turn = if open > 0.0 { d[1].atan2(d[0]) as f32 } else { time * 0.02 };
            let g = base.shift([0.0, 0.35 + (time * 0.1).sin() * 0.01, 0.0]).turned(1, -turn.to_degrees()).turned(2, 80.0).sized([1.0 / 16.0; 3]);
            let leaf = |o: f32| ((time * 0.03 + o).fract() * 1.6 - 0.3).clamp(0.0, 1.0);
            models::thing(&mut self.mv.art, "book#main", "enchantment/enchanting_table_book", &g, (self.light)([mid[0], mid[1] + 1.0, mid[2]]), |p| models::book(p, open, [leaf(0.25), leaf(0.75)]));
        } else if block.ends_with("campfire") {
            let Some(s) = self.sim.stores.get(&p) else { return };
            let first = match property("facing").unwrap_or("south") { "west" => 1, "north" => 2, "east" => 3, _ => 0 };
            for (i, s) in s.items.iter().take(4).enumerate().filter(|s| !s.1.empty()) {
                let g = base.shift([0.0, 0.449_218_75 - 0.5, 0.0]).turned(1, -(((i + first) % 4) as f32 * 90.0)).turned(0, 90.0).shift([-0.3125, -0.3125, 0.0]).sized([0.375; 3]);
                self.thing(s, &g, mid, [1.0; 3], self.near(at, 8.0), Where::Ground);
            }
        } else if block == "decorated_pot" {
            let light = (self.light)([mid[0], mid[1] + 1.0, mid[2]]);
            let sherds = f.more.get().sherds;
            // Back, left, right, front, as the pot faces.
            for (i, turn) in [180.0, 90.0, 270.0, 0.0].into_iter().enumerate().filter(|s| sherds[s.0] > 0) {
                let list = &horizon_vita_core::wares::lists().sherds;
                let name = list.get(sherds[i] as usize - 1).map_or("", |s| s.trim_end_matches("_pottery_sherd"));
                let Some(p) = art::named(&format!("entity/decorated_pot/{name}_pottery_pattern")) else { continue };
                let g = base.turned(1, -(facing + turn));
                sheet(&mut self.mv.art, &g, [-0.4375, 0.5], [0.4375, -0.5], 0.4385, [p.uv(1.0 / 16.0, 0.0), p.uv(15.0 / 16.0, 1.0)], models::tinted(light, 0.9, 255));
            }
        } else if block.ends_with("_shelf") {
            let Some(s) = self.sim.stores.get(&p) else { return };
            let light = (self.light)([mid[0], mid[1], mid[2]]);
            for (i, s) in s.items.iter().take(3).enumerate().filter(|s| !s.1.empty()) {
                let g = base.turned(1, -facing).shift([(i as f32 - 1.0) * 0.3125, 0.0, -0.25]).sized([0.25; 3]);
                self.thing(s, &g, mid, light, self.near(at, 8.0), Where::Screen);
            }
        }
    }
    /// `EntityRenderer.renderLeash`: two bands that hang between the ends, dark and light in turn.
    fn leads(&mut self) {
        let sim = self.sim;
        let mut ends: Vec<([f64; 3], [f64; 3])> = Vec::new();
        for m in &sim.mobs {
            let Some(t) = m.tie else { continue };
            let s = m.shown(self.part);
            let (sin, cos) = s.yaw.to_radians().sin_cos();
            // `getLeashOffset`: before its chest, or at the neck of horses and the like.
            let e = m.eye()[1] - m.at[1];
            let (up, on) = match m.species {
                Species::Horse | Species::Donkey | Species::Mule | Species::SkeletonHorse | Species::ZombieHorse => (e * 0.9, m.width() as f64 * 0.45),
                Species::Llama | Species::TraderLlama => (e * 0.75, m.width() as f64 * 0.5),
                _ => (e, m.width() as f64 * 0.4),
            };
            if let Some(to) = self.held(t) {
                ends.push(([s.at[0] - sin as f64 * on, s.at[1] + up, s.at[2] + cos as f64 * on], to));
            }
        }
        for c in &sim.crafts {
            if let Some(to) = c.leash.and_then(|t| self.held(t)) {
                let at: [f64; 3] = std::array::from_fn(|i| c.last[i] + (c.at[i] - c.last[i]) * self.part as f64);
                let (sin, cos) = c.yaw.sin_cos();
                ends.push(([at[0] - sin as f64 * 0.6, at[1] + 0.5, at[2] + cos as f64 * 0.6], to));
            }
        }
        for p in sim.knots() {
            let mid = p.map(|v| v as f64 + 0.5);
            let at = self.from_eye(mid, mid);
            if self.near(at, 64.0) {
                let light = (self.light)([mid[0], mid[1] + 1.0, mid[2]]);
                let f = Frame(Frame::EYE.0, [at[0], at[1] - 0.125, at[2]]).sized([-1.0 / 16.0, -1.0 / 16.0, 1.0 / 16.0]);
                models::thing(&mut self.mv.art, "leash_knot#main", "lead_knot/lead_knot", &f, light, |_| {});
            }
        }
        let white = art::picture(Picture::White);
        for (from, to) in ends {
            let a: Vec3 = std::array::from_fn(|i| (from[i] - self.eye[i]) as f32);
            if !self.near(a, 64.0) {
                continue;
            }
            let d: Vec3 = std::array::from_fn(|i| (to[i] - from[i]) as f32);
            let l = (d[0] * d[0] + d[2] * d[2]).sqrt().max(1e-3);
            let side = [d[2] / l * 0.025, 0.0, -d[0] / l * 0.025];
            let (la, lb) = ((self.light)(from), (self.light)(to));
            let point = |t: f32| [a[0] + d[0] * t, a[1] + if d[1] > 0.0 { d[1] * t * t } else { d[1] - d[1] * (1.0 - t) * (1.0 - t) }, a[2] + d[2] * t];
            const STEPS: usize = 16;
            for i in 0..STEPS {
                let (t, u) = (i as f32 / STEPS as f32, (i + 1) as f32 / STEPS as f32);
                let (p, q) = (point(t), point(u));
                let k = if i % 2 == 0 { 0.7 } else { 1.0 };
                let light: Vec3 = std::array::from_fn(|i| la[i] + (lb[i] - la[i]) * t);
                let color = models::tinted(times(light, [0.5 * k, 0.4 * k, 0.3 * k]), 1.0, 255);
                let add = |p: Vec3, x: f32, y: f32| [p[0] + side[0] * x, p[1] + y, p[2] + side[2] * x];
                models::card(&mut self.mv.art, [add(p, -1.0, 0.05), add(p, 1.0, 0.0), add(q, 1.0, 0.0), add(q, -1.0, 0.05)], white, color);
                models::card(&mut self.mv.art, [add(p, -1.0, 0.0), add(p, 1.0, 0.05), add(q, 1.0, 0.05), add(q, -1.0, 0.0)], white, color);
            }
        }
    }
    /// `getRopeHoldPosition`.
    fn held(&self, t: Tie) -> Option<[f64; 3]> {
        match t {
            Tie::Player if self.outside => {
                let p = &self.sim.player;
                let e = p.eye(self.part);
                Some([e[0], e[1] - 0.3 * p.pose.eye() as f64, e[2]])
            }
            Tie::Player => Some(self.hand([-0.39, -0.6, 0.3])),
            Tie::Post(p) => Some([p[0] as f64 + 0.5, p[1] as f64 + 0.575, p[2] as f64 + 0.5]),
            Tie::Mob(id) => self.sim.mobs.iter().find(|m| m.id == id).map(|m| {
                let s = m.shown(self.part);
                [s.at[0], s.at[1] + m.height() as f64 * 0.7, s.at[2]]
            }),
        }
    }
    /// A place beside the eye: to the left, up and ahead.
    fn hand(&self, [left, up, ahead]: Vec3) -> [f64; 3] {
        if self.outside {
            // `FishingHookRenderer.getPlayerHandPos`, for whoever sees the hand.
            let p = &self.sim.player;
            let (sin, cos) = self.sim.figure.yaw(self.part).to_radians().sin_cos();
            let (side, ahead) = (left.signum() * 0.35, 0.8);
            let d = [cos * side - sin * ahead, -0.45 - if p.pose == Pose::Crouching { 0.1875 } else { 0.0 }, sin * side + cos * ahead];
            let e = p.eye(self.part);
            return std::array::from_fn(|i| e[i] + d[i] as f64);
        }
        let (yaw, pitch) = (self.yaw, self.sim.player.pitch);
        let (sin, cos) = yaw.sin_cos();
        let (nod, level) = pitch.sin_cos();
        let (up, ahead) = (up * level - ahead * nod, up * nod + ahead * level);
        let d = [left * cos - ahead * sin, up, left * sin + ahead * cos];
        std::array::from_fn(|i| self.eye[i] + d[i] as f64)
    }
    fn hook(&mut self) {
        let Some(h) = &self.sim.hook else { return };
        let at = self.from_eye(h.last, h.at);
        let light = (self.light)(h.at);
        if let Some(p) = art::named("entity/fishing/fishing_hook") {
            let c = models::facing([at[0], at[1] + 0.25, at[2]], self.yaw, self.nod, 0.5);
            models::card(&mut self.mv.art, c, p, models::tinted(light, 1.0, 255));
        }
        // The line goes to the rod's tip, wherever that hand is.
        let left = self.sim.inventory.hand().name() != "fishing_rod";
        let tip = self.hand([if left { 0.55 } else { -0.55 }, -0.12, 0.9]);
        let to: Vec3 = std::array::from_fn(|i| (tip[i] - self.eye[i]) as f32 - at[i]);
        let white = art::picture(Picture::White);
        let point = |t: f32| [at[0] + to[0] * t, at[1] + to[1] * (t * t + t) * 0.5 + 0.25 * (1.0 - t), at[2] + to[2] * t];
        for i in 0..16 {
            let (p, q) = (point(i as f32 / 16.0), point((i + 1) as f32 / 16.0));
            line(&mut self.mv.art, p, q, white, [0, 0, 0, 255], 0.0011);
        }
    }
    /// `LightningBoltRenderer`: a crooked way down with branches, in four shells.
    fn bolts(&mut self) {
        let white = art::picture(Picture::White);
        for b in &self.sim.bolts {
            let at = self.from_eye(b.at, b.at);
            let mut r = Random::new(b.seed);
            let (mut xs, mut zs) = ([0.0f32; 8], [0.0f32; 8]);
            let (mut x, mut z) = (0.0, 0.0);
            for h in (0..8).rev() {
                (xs[h], zs[h]) = (x, z);
                x += (r.int(11) - 5) as f32;
                z += (r.int(11) - 5) as f32;
            }
            for shell in 0..3 {
                let mut r = Random::new(b.seed);
                for branch in 0..3 {
                    let top = 7 - branch;
                    let low = if branch > 0 { top - 2 } else { 0 };
                    let (mut x0, mut z0) = (xs[top as usize] - x, zs[top as usize] - z);
                    for h in (low..=top).rev() {
                        let (x1, z1) = (x0, z0);
                        let n = if branch == 0 { 11 } else { 31 };
                        x0 += (r.int(n) - n / 2) as f32;
                        z0 += (r.int(n) - n / 2) as f32;
                        let wide = |k: f32| (0.1 + shell as f32 * 0.2) * if branch == 0 { k * 0.1 + 1.0 } else { 1.0 };
                        let (a, c) = (wide(h as f32), wide(h as f32 - 1.0));
                        let (y0, y1) = (h as f32 * 16.0, (h + 1) as f32 * 16.0);
                        let p = |x: f32, y: f32, z: f32| [at[0] + x, at[1] + y, at[2] + z];
                        for (i, j) in [((1.0, 1.0), (1.0, -1.0)), ((1.0, -1.0), (-1.0, -1.0)), ((-1.0, -1.0), (-1.0, 1.0)), ((-1.0, 1.0), (1.0, 1.0))] {
                            let c = [p(x0 + i.0 * c, y0, z0 + i.1 * c), p(x1 + i.0 * a, y1, z1 + i.1 * a), p(x1 + j.0 * a, y1, z1 + j.1 * a), p(x0 + j.0 * c, y0, z0 + j.1 * c)];
                            models::card(&mut self.mv.glass, c, white, [205, 205, 255, 90]);
                        }
                    }
                }
            }
        }
    }
}
/// The yaw of whoever looks out from a wall with this side.
const FACES: [f32; 6] = [0.0, 0.0, 180.0, 0.0, 90.0, 270.0];
fn wrap(d: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (d + PI).rem_euclid(TAU) - PI
}
/// A line as wide as it is far, so that it is always as thin on the screen.
fn line(out: &mut Vec<Vertex>, p: Vec3, q: Vec3, white: Patch, color: [u8; 4], k: f32) {
    let d: Vec3 = std::array::from_fn(|i| q[i] - p[i]);
    let n = [d[1] * p[2] - d[2] * p[1], d[2] * p[0] - d[0] * p[2], d[0] * p[1] - d[1] * p[0]];
    let l = math::dot(n, n).sqrt().max(1e-6);
    let side = |a: Vec3, s: f32| {
        let w = math::dot(a, a).sqrt() * k * s / l;
        std::array::from_fn(|i| a[i] + n[i] * w)
    };
    models::card(out, [side(p, 1.0), side(p, -1.0), side(q, -1.0), side(q, 1.0)], white, color);
}
/// A line of writing around the middle of a frame, a pixel to a unit, y down.
fn words(out: &mut Vec<Vertex>, f: &Frame, text: &str, y: f32, color: [u8; 4]) {
    let Some(sheet_) = art::named("font/ascii") else { return };
    let all: f32 = text.chars().map(|c| font::letter(c).1).sum();
    let size = art::size().map(|v| v as f32);
    let mut x = -all / 2.0;
    for c in text.chars() {
        let (at, wide) = font::letter(c);
        if c != ' ' {
            let uv = |dx: f32, dy: f32| [(sheet_.0 as f32 + at[0] + dx) / size[0], (sheet_.1 as f32 + at[1] + dy) / size[1]];
            sheet(out, f, [x, y], [x + 8.0, y + 8.0], 0.0, [uv(0.02, 0.02), uv(7.98, 7.98)], color);
        }
        x += wide;
    }
}

/// What the hands hold, in eye space, for things of a shape of their own.
pub fn shield(out: &mut Vec<Vertex>, m: &Mat4, light: Vec3) {
    models::thing(out, "shield#main", "shield/shield_base_nopattern", &Frame::EYE.then(m), light, |_| {});
    models::far_first(out);
}
pub fn trident(out: &mut Vec<Vertex>, m: &Mat4, light: Vec3) {
    models::thing(out, "trident#main", "trident/trident", &Frame::EYE.then(m), light, |_| {});
    models::far_first(out);
}
/// A trident on its way.
pub fn thrown(out: &mut Vec<Vertex>, at: Vec3, v: Vec3, light: Vec3) {
    let across = (v[0] * v[0] + v[2] * v[2]).sqrt();
    let (yaw, pitch) = (v[0].atan2(v[2]).to_degrees(), v[1].atan2(across).to_degrees());
    let f = Frame(Frame::EYE.0, at).turned(1, yaw - 90.0).turned(2, pitch + 90.0).sized([1.0 / 16.0; 3]);
    models::thing(out, "trident#main", "trident/trident", &f, light, |_| {});
}
/// The land a map shows, as pixels.
pub fn paint(m: &Map) -> Vec<u8> {
    let shades: Vec<[u8; 4]> = (0..=255).map(Map::color).collect();
    m.colors.iter().flat_map(|&c| shades[c as usize]).collect()
}
