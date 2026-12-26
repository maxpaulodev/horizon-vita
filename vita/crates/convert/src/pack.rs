//! Makes `game.hvp` from the player's own game jar: the mobs' shapes and skins, items, hearts, font and the rest of
//! what is no block. The file is the player's alone, as the jar is.
use crate::classfile::Models;
use crate::java::{Order, building, picture};
use horizon_assets::zip::Zip;
use horizon_vita_core::items::Thing;
use horizon_vita_core::mobs::Species;
use horizon_vita_core::pack::{Cube, Layer, PICTURES, Pack, Part, Patch};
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
    fn map(mut self, f: impl Fn(Pixel) -> Pixel) -> Image {
        self.px.iter_mut().for_each(|p| *p = f(*p));
        self
    }
}

const SIDE: usize = 512;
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

fn item_picture(t: Thing) -> String {
    match t {
        Thing::Sword | Thing::Pickaxe | Thing::Axe | Thing::Shovel => format!("iron_{}", t.name()),
        Thing::Seeds => "wheat_seeds".into(),
        Thing::Meat => "cooked_beef".into(),
        Thing::Egg(Species::Puffer) => "creeper_spawn_egg".into(),
        Thing::Egg(s) => format!("{}_spawn_egg", s.name()),
        t => t.name(),
    }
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
    for t in Thing::all() {
        let name = item_picture(t);
        let at = sheet.put(&read(&format!("item/{name}"))?)?;
        pack.items.push((name, at));
    }
    let white = Image { w: 4, h: 4, px: vec![[255; 4]; 16] };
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
    ];
    for p in &pictures {
        pack.pictures.push(sheet.put(p)?);
    }

    // Blocks that are held as a flat picture: plants, torches and such.
    let json = |path: &str| -> serde_json::Value { zip.read(&format!("assets/minecraft/{path}.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() };
    let bare = |s: &str| s.trim_start_matches("minecraft:").to_string();
    let grass = read("colormap/grass")?;
    let mut names: Vec<String> = building(&zip, &Order::read(&zip)).into_iter().map(|b| b.0).collect();
    names.dedup();
    for name in names {
        let item = json(&format!("items/{name}"));
        let Some(model) = item["model"]["model"].as_str().map(|m| json(&format!("models/{}", bare(m)))) else { continue };
        let (Some("item/generated"), Some(texture)) = (model["parent"].as_str().map(|p| p.trim_start_matches("minecraft:")), model["textures"]["layer0"].as_str()) else { continue };
        let tint = &item["model"]["tints"][0];
        let tint = if let Some(v) = tint["value"].as_i64() {
            [(v >> 16) as u8, (v >> 8) as u8, v as u8]
        } else if let (Some(heat), Some(rain)) = (tint["temperature"].as_f64(), tint["downfall"].as_f64()) {
            let p = grass.px[((1.0 - rain * heat) * 255.0) as usize * 256 + ((1.0 - heat) * 255.0) as usize];
            [p[0], p[1], p[2]]
        } else {
            [255; 3]
        };
        let Ok(picture) = read(&bare(texture)) else { continue };
        let picture = picture.cut(0, 0, 16, 16).map(|p| [0, 1, 2, 3].map(|c| if c == 3 { p[3] } else { (p[c] as u32 * tint[c] as u32 / 255) as u8 }));
        pack.flat.push((name, sheet.put(&picture)?));
    }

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
