//! Makes `game.hvp` from the player's own game jar: the mobs' shapes and skins, items, hearts, font and the rest of
//! what is no block. The file is the player's alone, as the jar is.
use crate::classfile::Models;
use crate::facts::{Data, bare, chests, cookbook, facts, spoils};
use crate::java::{Order, building, picture};
use horizon_assets::zip::Zip;
use horizon_vita_core::blocks::{Kind, kind};
use horizon_vita_core::mobs::Species;
use horizon_vita_core::pack::{View, Where, Cube, Layer, PICTURES, Pack, Part, Patch};
use std::collections::HashMap;
use std::path::Path;

type Pixel = [u8; 4];
struct Image {
    w: usize,
    h: usize,
    px: Vec<Pixel>,
}
impl Image {
    fn cut(&self, x: usize, y: usize, w: usize, h: usize) -> Image {
        Image { w, h, px: (0..w * h).map(|i| self.px[(y + i / w) * self.w + x + i % w]).collect() }
    }
    /// Lays another picture on this one.
    fn lay(&mut self, o: &Image, x: usize, y: usize) {
        for (i, p) in o.px.iter().enumerate().filter(|(_, p)| p[3] > 127) {
            self.px[(y + i / o.w) * self.w + x + i % o.w] = *p;
        }
    }
    fn map(mut self, f: impl Fn(Pixel) -> Pixel) -> Image {
        self.px.iter_mut().for_each(|p| *p = f(*p));
        self
    }
}

const SIDE: usize = 1024;
/// The sheet, filled shelf by shelf.
struct Sheet {
    px: Vec<u8>,
    at: [usize; 3],
}
impl Sheet {
    fn put(&mut self, i: &Image) -> Result<Patch, String> {
        let [mut x, mut y, mut tall] = self.at;
        if x + i.w > SIDE {
            (x, y, tall) = (0, y + tall, 0);
        }
        if y + i.h > SIDE {
            return Err("the pictures do not fit the sheet".into());
        }
        for (n, p) in i.px.iter().enumerate() {
            self.px[((y + n / i.w) * SIDE + x + n % i.w) * 4..][..4].copy_from_slice(p);
        }
        self.at = [x + i.w, y, tall.max(i.h)];
        Ok(Patch(x as u16, y as u16, i.w as u16, i.h as u16))
    }
}

/// How dark and how clear a picture is that the game adds to the sky instead of laying it over.
fn added(p: Pixel) -> Pixel {
    let a = p[0].max(p[1]).max(p[2]);
    if a == 0 { [0; 4] } else { [0, 1, 2, 3].map(|c| if c == 3 { a } else { (p[c] as u32 * 255 / a as u32) as u8 }) }
}
/// A crack multiplies what is under it by twice its grey; laid over, that is black of the right clearness.
fn crack(p: Pixel) -> Pixel {
    [0, 0, 0, if p[3] < 26 { 0 } else { 255u32.saturating_sub(p[0] as u32 * 2) as u8 }]
}

/// Where a layer comes from: class, method, texture, and whether it is wool.
type Source = (&'static str, &'static str, &'static str, bool);
fn sources(s: Species) -> [&'static [Source]; 2] {
    const BODY: &str = "createBodyLayer";
    match s {
        Species::Pig => [&[("animal/pig/PigModel", BODY, "pig/pig_temperate", false)], &[("animal/pig/BabyPigModel", BODY, "pig/pig_temperate_baby", false)]],
        Species::Cow => [&[("animal/cow/CowModel", BODY, "cow/cow_temperate", false)], &[("animal/cow/BabyCowModel", BODY, "cow/cow_temperate_baby", false)]],
        Species::Sheep => [
            &[("animal/sheep/SheepModel", BODY, "sheep/sheep", false), ("animal/sheep/SheepFurModel", "createFurLayer", "sheep/sheep_wool", true)],
            &[("animal/sheep/BabySheepModel", BODY, "sheep/sheep_baby", false), ("animal/sheep/BabySheepModel", BODY, "sheep/sheep_wool_baby", true)],
        ],
        Species::Chicken => [&[("animal/chicken/AdultChickenModel", BODY, "chicken/chicken_temperate", false)], &[("animal/chicken/BabyChickenModel", BODY, "chicken/chicken_temperate_baby", false)]],
        Species::Zombie => [&[("HumanoidModel", "createMesh", "zombie/zombie", false)], &[]],
        Species::Skeleton => [&[("monster/skeleton/SkeletonModel", BODY, "skeleton/skeleton", false)], &[]],
        Species::Spider => [&[("monster/spider/SpiderModel", "createSpiderBodyLayer", "spider/spider", false)], &[]],
        Species::Puffer => [&[("monster/creeper/CreeperModel", BODY, "creeper/creeper", false)], &[]],
    }
}

pub fn build(jar: &Path) -> Result<Pack, String> {
    let zip = Zip::open(jar).map_err(|e| format!("{}: {e}", jar.display()))?;
    let read = |path: &str| -> Result<Image, String> {
        let bytes = zip.read(&format!("assets/minecraft/textures/{path}.png")).map_err(|e| format!("{path}: {e}"))?;
        let (w, h, px) = picture(&bytes).ok_or_else(|| format!("{path}: not a picture"))?;
        Ok(Image { w, h, px })
    };
    let mut sheet = Sheet { px: vec![0; SIDE * SIDE * 4], at: [0; 3] };
    let mut pack = Pack { size: SIDE as u32, ..Default::default() };

    let mut models = Models::new(&zip);
    let mut skins: HashMap<&str, Patch> = HashMap::new();
    for s in Species::ALL {
        let mut both: [Vec<Layer>; 2] = Default::default();
        for (layers, from) in both.iter_mut().zip(sources(s)) {
            for &(class, method, texture, wool) in from {
                let skin = read(&format!("entity/{texture}"))?;
                let made = models.layer(class, method, [skin.w as i32, skin.h as i32])?;
                if made.texture != [skin.w as i32, skin.h as i32] {
                    return Err(format!("{texture} is not of the size its model takes"));
                }
                let at = match skins.get(texture) {
                    Some(&p) => p,
                    None => *skins.entry(texture).or_insert(sheet.put(&skin)?),
                };
                layers.push(Layer { skin: [at.0, at.1], wool, parts: parts(&made.parts, &skin)? });
            }
        }
        pack.mobs.push(both);
    }

    for i in 0..10 {
        pack.cracks.push(sheet.put(&read(&format!("block/destroy_stage_{i}"))?.map(crack))?);
    }
    let white = Image { w: 4, h: 4, px: vec![[255; 4]; 16] };
    // A chest's screen is two parts of one for six rows.
    let rows = read("gui/container/generic_54")?;
    let mut chest = Image { w: 176, h: 167, px: vec![[0; 4]; 176 * 167] };
    chest.lay(&rows.cut(0, 0, 176, 71), 0, 0);
    chest.lay(&rows.cut(0, 126, 176, 96), 0, 71);
    let skin = read("entity/player/wide/steve")?;
    let mut me = Image { w: 16, h: 32, px: vec![[0; 4]; 16 * 32] };
    for ([u, v, w, h], x, y) in [([8, 8, 8, 8], 4, 0), ([20, 20, 8, 12], 4, 8), ([44, 20, 4, 12], 0, 8), ([36, 52, 4, 12], 12, 8), ([4, 20, 4, 12], 4, 20), ([20, 52, 4, 12], 8, 20), ([40, 8, 8, 8], 4, 0)] {
        me.lay(&skin.cut(u, v, w, h), x, y);
    }
    let screen = |name: &str| read(&format!("gui/container/{name}")).map(|i| i.cut(0, 0, 176, 166));
    let pictures: [Image; PICTURES] = [
        read("environment/celestial/sun")?.map(added),
        read("environment/celestial/moon/full_moon")?.map(added),
        read("gui/sprites/hud/heart/full")?,
        read("gui/sprites/hud/heart/half")?,
        read("gui/sprites/hud/heart/container")?,
        read("gui/sprites/hud/air")?,
        white,
        read("particle/generic_5")?,
        read("particle/flame")?,
        read("particle/heart")?,
        read("entity/projectiles/arrow")?.cut(0, 0, 16, 5),
        read("gui/sprites/hud/crosshair")?,
        read("gui/sprites/hud/hotbar")?,
        read("gui/sprites/hud/hotbar_selection")?,
        read("entity/player/wide/steve")?.cut(40, 16, 16, 16),
        read("item/bow")?,
        read("gui/sprites/hud/food_full")?,
        read("gui/sprites/hud/food_half")?,
        read("gui/sprites/hud/food_empty")?,
        read("gui/sprites/hud/armor_full")?,
        read("gui/sprites/hud/armor_half")?,
        read("gui/sprites/hud/armor_empty")?,
        screen("inventory")?,
        screen("crafting_table")?,
        chest,
        screen("furnace")?,
        screen("stonecutter")?,
        read("gui/sprites/container/furnace/lit_progress")?,
        read("gui/sprites/container/furnace/burn_progress")?,
        me,
        read("gui/sprites/container/slot/helmet")?,
        read("gui/sprites/container/slot/chestplate")?,
        read("gui/sprites/container/slot/leggings")?,
        read("gui/sprites/container/slot/boots")?,
        read("item/bow_pulling_0")?,
        read("item/bow_pulling_1")?,
        read("item/bow_pulling_2")?,
        rows.cut(0, 0, 176, 222),
        read("gui/sprites/hud/experience_bar_background")?,
        read("gui/sprites/hud/experience_bar_progress")?,
        read("entity/experience/experience_orb")?,
        read("environment/rain")?,
        read("environment/snow")?,
    ];
    for p in &pictures {
        pack.pictures.push(sheet.put(p)?);
    }

    let data = Data(&zip);
    let grass = read("colormap/grass")?;
    let look = Look { data: &data, read: &read, grass: &grass };
    let mut blocks: Vec<String> = building(&zip, &Order::read(&zip)).into_iter().map(|b| b.0).collect();
    blocks.dedup();
    // Blocks that are held as a flat picture: plants, torches, doors.
    for name in &blocks {
        if let Some(picture) = look.flat(name) {
            pack.flat.push((name.clone(), sheet.put(&picture)?));
        }
    }
    // Everything that is no block one can build with, in the order the game lists it.
    let order = crate::classfile::fields(&zip, "net/minecraft/world/item/Items");
    let place = |n: &str| order.iter().position(|f| f.eq_ignore_ascii_case(n)).unwrap_or(order.len());
    let mut items: Vec<&str> = zip.names().filter_map(|n| n.strip_prefix("assets/minecraft/items/")?.strip_suffix(".json")).filter(|n| kind(n) == Kind::Crop || !blocks.iter().any(|b| b == n)).collect();
    // Those that would put down a block this client cannot have yet come last; the game's own tools not at all.
    items.retain(|n| !matches!(*n, "barrier" | "light" | "structure_void" | "debug_stick" | "knowledge_book"));
    let later = |n: &str| zip.names().any(|f| f.strip_prefix("assets/minecraft/blockstates/").is_some_and(|f| f.strip_suffix(".json") == Some(n)));
    items.sort_by_cached_key(|n| (later(n), place(n), *n));
    for name in items {
        if let Some(picture) = look.flat(name) {
            pack.items.push((name.into(), sheet.put(&picture)?));
        }
    }
    for name in blocks.iter().chain(pack.items.iter().map(|i| &i.0)) {
        let flat = look.flat(name).is_some();
        let usual = [Where::Screen, Where::Hand, Where::Ground].map(|p| View::usual(p, !flat));
        let seen = look.views(name, usual);
        if seen != usual {
            pack.views.push((name.clone(), seen));
        }
    }
    pack.facts = facts(&data, &blocks)?;
    let known: Vec<String> = blocks.iter().cloned().chain(pack.items.iter().map(|i| i.0.clone())).collect();
    let book = cookbook(&data, &known);
    (pack.sets, pack.recipes, pack.cooking) = (book.sets, book.recipes, book.cooking);
    pack.chests = chests(&data);
    pack.spoils = Species::ALL.iter().map(|s| spoils(&data, if *s == Species::Puffer { "creeper" } else { s.name() })).collect();

    let font = read("font/ascii")?;
    if (font.w, font.h) != (128, 128) {
        return Err("the font is not of the known size".into());
    }
    // As the game does: a character ends with its last column that holds anything, and one clear pixel follows.
    pack.widths = (0..256usize).map(|c| {
        let last = (0..8).rev().find(|x| (0..8).any(|y| font.px[(c / 16 * 8 + y) * 128 + c % 16 * 8 + x][3] > 0));
        if c == 32 { 4 } else { last.map_or(0, |x| x as u8 + 2) }
    }).collect();
    pack.font = font.px.into_iter().flatten().collect();
    pack.sheet = sheet.px;
    Ok(pack)
}

type Read<'a> = &'a dyn Fn(&str) -> Result<Image, String>;
struct Look<'a> {
    data: &'a Data<'a>,
    read: Read<'a>,
    grass: &'a Image,
}
impl Look<'_> {
    /// An item's picture, where it is a flat one: its layers in their colours, one on the other.
    fn flat(&self, name: &str) -> Option<Image> {
        let item = self.data.json(&format!("assets/minecraft/items/{name}.json"));
        let plain = plain_model(&item["model"])?;
        let first = self.data.json(&format!("assets/minecraft/models/{}.json", bare(plain["model"].as_str()?)));
        let mut layers: Vec<Option<String>> = vec![None; 4];
        let mut model = first;
        loop {
            for (i, l) in layers.iter_mut().enumerate() {
                if l.is_none() {
                    *l = model["textures"][format!("layer{i}")].as_str().map(|t| bare(t).to_string());
                }
            }
            match bare(model["parent"].as_str()?) {
                "item/generated" | "builtin/generated" => break,
                parent => model = self.data.json(&format!("assets/minecraft/models/{parent}.json")),
            }
        }
        let mut out = Image { w: 16, h: 16, px: vec![[0; 4]; 256] };
        for (i, texture) in layers.iter().enumerate() {
            let Some(p) = texture.as_ref().and_then(|t| (self.read)(t).ok()).filter(|p| p.w == 16 && p.h >= 16) else { continue };
            let tint = self.tint(&plain["tints"][i]);
            out.lay(&p.cut(0, 0, 16, 16).map(|p| [0, 1, 2, 3].map(|c| if c == 3 { p[3] } else { (p[c] as u32 * tint[c] as u32 / 255) as u8 })), 0, 0);
        }
        out.px.iter().any(|p| p[3] > 0).then_some(out)
    }
    /// How the item is laid on the screen, in the hand and on the ground, where its model says.
    fn views(&self, name: &str, usual: [View; 3]) -> [View; 3] {
        let item = self.data.json(&format!("assets/minecraft/items/{name}.json"));
        let Some(first) = shape(&item["model"]) else { return usual };
        let mut out = usual;
        for (i, (view, place)) in out.iter_mut().zip(["gui", "firstperson_righthand", "ground"]).enumerate() {
            let mut at = bare(first).to_string();
            loop {
                let model = self.data.json(&format!("assets/minecraft/models/{at}.json"));
                let d = &model["display"][place];
                if d.is_object() {
                    let three = |k: &str, or: f64| -> [f32; 3] { std::array::from_fn(|i| d[k][i].as_f64().unwrap_or(or) as f32) };
                    *view = View { turn: three("rotation", 0.0), at: three("translation", 0.0), size: three("scale", 1.0)[0] };
                    // Chests are drawn here as blocks that look north, by the game as models that look south.
                    if name.ends_with("chest") && i < 2 {
                        view.turn[1] += 180.0;
                    }
                    break;
                }
                match model["parent"].as_str() {
                    Some(p) => at = bare(p).to_string(),
                    None => break,
                }
            }
        }
        out
    }
    fn tint(&self, tint: &serde_json::Value) -> [u8; 3] {
        if let Some(v) = tint["value"].as_i64().or_else(|| tint["default"].as_i64()) {
            [(v >> 16) as u8, (v >> 8) as u8, v as u8]
        } else if let (Some(heat), Some(rain)) = (tint["temperature"].as_f64(), tint["downfall"].as_f64()) {
            let p = self.grass.px[((1.0 - rain * heat) * 255.0) as usize * 256 + ((1.0 - heat) * 255.0) as usize];
            [p[0], p[1], p[2]]
        } else {
            [255; 3]
        }
    }
}
/// The model that says how an item is laid, special ones included.
fn shape(v: &serde_json::Value) -> Option<&str> {
    if v.is_null() {
        return None;
    }
    v["base"].as_str().or_else(|| v["model"].as_str()).or_else(|| ["fallback", "on_false"].iter().find_map(|k| shape(&v[*k]))).or_else(|| shape(&v["models"][0]))
}
/// The model an item has when nothing is special about it.
fn plain_model(v: &serde_json::Value) -> Option<&serde_json::Value> {
    if v.is_null() {
        return None;
    }
    if v["model"].is_string() && v["type"].as_str().is_none_or(|t| bare(t) == "model") {
        return Some(v);
    }
    ["fallback", "on_false"].iter().find_map(|k| plain_model(&v[*k])).or_else(|| plain_model(&v["entries"][0]["model"])).or_else(|| plain_model(&v["cases"][0]["model"])).or_else(|| plain_model(&v["models"][0]))
}

/// The game's parts in this client's space: y up, the front toward +z, the feet at 0.
fn parts(from: &[crate::classfile::Part], skin: &Image) -> Result<Vec<Part>, String> {
    let mut out: Vec<Part> = Vec::new();
    for p in from.iter().skip(1) {
        let parent = p.parent.unwrap_or(0);
        let [x, y, z, a, b, c] = p.pose;
        let mut cubes = Vec::new();
        for q in &p.cubes {
            let [w, h, d] = q.size.map(|v| v as usize);
            // Shapes no wider than a pixel's part and nets with nothing on them are not worth drawing.
            let (u, v) = (q.uv[0] as usize, q.uv[1] as usize);
            let seen = (0..(h + d) * (w + d) * 2).any(|i| {
                let (x, y) = (i % ((w + d) * 2), i / ((w + d) * 2));
                (y >= d || (d..d + 2 * w).contains(&x)) && u + x < skin.w && v + y < skin.h && skin.px[(v + y) * skin.w + u + x][3] > 25
            });
            if seen {
                cubes.push(Cube { from: [q.from[0], -q.from[1] - q.size[1], -q.from[2] - q.size[2]], size: q.size, grow: q.grow, uv: [u as u16, v as u16], mirror: q.mirror });
            }
        }
        out.push(Part {
            name: p.name.clone(),
            parent: parent.checked_sub(1).map(|i| i as u8),
            pivot: [x, if parent == 0 { 24.0 - y } else { -y }, -z],
            turn: [a, b, -c],
            cubes,
        });
    }
    if out.is_empty() || out.len() > 200 { Err("a model of an unknown shape".into()) } else { Ok(out) }
}
