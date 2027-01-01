//! Makes `game.hvp` from the player's own game jar: the mobs' shapes and skins, items, hearts, font and the rest of
//! what is no block. The file is the player's alone, as the jar is.
use crate::facts::{Data, bare, chests, cookbook, facts, spoils};
use crate::java::{Order, building, picture};
use horizon_assets::zip::Zip;
use horizon_vita_core::blocks::{Kind, kind};
use horizon_vita_core::anim::key;
use horizon_vita_core::mobs::Species;
use horizon_vita_core::specks::Bit;
use horizon_vita_core::pack::{Biome, Channel, Cube, Face, Model, Motion, PICTURES, PLACES, Pack, Part, Patch, Still, View, Where};
use serde_json::Value;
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

const WIDE: usize = 2048;
const HIGH: usize = 2048;
/// The lowest rows are left free for the maps players draw.
const USED: usize = HIGH - 128;
/// All the pictures that go on the sheet. They are laid out together at the end, the highest first.
#[derive(Default)]
struct Sheet(Vec<Image>);
impl Sheet {
    /// Until they are laid out a picture's place is its number.
    fn put(&mut self, i: &Image) -> Result<Patch, String> {
        self.0.push(Image { w: i.w, h: i.h, px: i.px.clone() });
        let n = u16::try_from(self.0.len() - 1).map_err(|_| "too many pictures")?;
        Ok(Patch(n, 0, i.w as u16, i.h as u16))
    }
    /// The pixels, and where each picture is.
    fn lay(self) -> Result<(Vec<u8>, Vec<[u16; 2]>), String> {
        let mut order: Vec<usize> = (0..self.0.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse((self.0[i].h, self.0[i].w)));
        let (mut px, mut at) = (vec![0; WIDE * HIGH * 4], vec![[0; 2]; self.0.len()]);
        // How far each shelf is filled, where it starts and how high it is.
        let mut shelves: Vec<[usize; 3]> = Vec::new();
        for n in order {
            let i = &self.0[n];
            let k = match shelves.iter().position(|s| s[0] + i.w <= WIDE) {
                Some(k) => k,
                None => {
                    let y = shelves.last().map_or(0, |s| s[1] + s[2]);
                    if y + i.h > USED {
                        return Err("the pictures do not fit the sheet".into());
                    }
                    shelves.push([0, y, i.h]);
                    shelves.len() - 1
                }
            };
            let [x, y, _] = shelves[k];
            for (k, p) in i.px.iter().enumerate() {
                px[((y + k / i.w) * WIDE + x + k % i.w) * 4..][..4].copy_from_slice(p);
            }
            shelves[k][0] += i.w;
            at[n] = [x as u16, y as u16];
        }
        println!("pictures: {} of {USED} rows", shelves.last().map_or(0, |s| s[1] + s[2]));
        Ok((px, at))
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

pub fn build(jar: &Path, prepared: &Path) -> Result<Pack, String> {
    let zip = Zip::open(jar).map_err(|e| format!("{}: {e}", jar.display()))?;
    let read = |path: &str| -> Result<Image, String> {
        let bytes = zip.read(&format!("assets/minecraft/textures/{path}.png")).map_err(|e| format!("{path}: {e}"))?;
        let (w, h, px) = picture(&bytes).ok_or_else(|| format!("{path}: not a picture"))?;
        Ok(Image { w, h, px })
    };
    let mut sheet = Sheet::default();
    let mut pack = Pack { size: [WIDE as u32, HIGH as u32], ..Default::default() };

    let table = |name: &str| -> Result<Value, String> {
        let path = prepared.join(name);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
    };
    dressed(&table("entity-models.json")?, &read, &mut sheet, &mut pack)?;
    pack.motions = motions(&table("mob-data.json")?["animations"])?;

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
        read("gui/container/villager")?.cut(0, 0, 276, 166),
        read("gui/sprites/container/villager/trade_arrow")?,
        read("gui/sprites/container/villager/trade_arrow_out_of_stock")?,
        read("gui/sprites/container/villager/experience_bar_background")?,
        read("gui/sprites/container/villager/experience_bar_current")?,
        screen("dispenser")?,
        read("gui/container/hopper")?.cut(0, 0, 176, 133),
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
    let all: std::collections::BTreeSet<&str> = zip.names().filter_map(|n| n.strip_prefix("assets/minecraft/items/")?.strip_suffix(".json")).collect();
    for name in all {
        let flat = look.flat(name).is_some();
        let usual = [Where::Screen, Where::Hand, Where::Ground, Where::Third, Where::ThirdLeft].map(|p| View::usual(p, !flat));
        let seen = look.views(name, usual);
        if seen != usual {
            pack.views.push((name.into(), seen));
        }
    }
    // Several kinds share the same puffs.
    let mut laid: HashMap<String, Patch> = HashMap::new();
    for bit in Bit::ALL {
        let mut all = Vec::new();
        for t in data.json(&format!("assets/minecraft/particles/{}.json", bit.name()))["textures"].as_array().cloned().unwrap_or_default() {
            let name = crate::facts::bare(t.as_str().unwrap_or("")).to_string();
            if !laid.contains_key(&name) {
                let mut i = read(&format!("particle/{name}"))?;
                // Those that move are strips of pictures; the first will do.
                if i.h > i.w && i.h % i.w == 0 {
                    i = i.cut(0, 0, i.w, i.w);
                }
                laid.insert(name.clone(), sheet.put(&i)?);
            }
            all.push(laid[&name]);
        }
        pack.bits.push(all);
    }
    for name in named(&zip) {
        let i = read(&name)?;
        // The screens lie in the corner of larger pictures.
        let i = match name.strip_prefix("gui/container/") {
            Some("beacon") => i.cut(0, 0, 230, 219),
            Some(n) if n.starts_with("creative_inventory/") => i.cut(0, 0, 195, 136),
            Some(_) => i.cut(0, 0, 176, 166),
            None if name == "gui/recipe_book" => i.cut(1, 1, 147, 166),
            None if name.starts_with("entity/banner/") => i.cut(0, 0, 42, 41),
            None if name.starts_with("mob_effect/") || name.starts_with("item/") && i.h > i.w => i.cut(0, 0, i.w, i.w),
            None => i,
        };
        pack.named.push((name, sheet.put(&i)?));
    }
    let wares: std::collections::BTreeMap<String, Value> = serde_json::from_value(table("items.json")?).map_err(|e| format!("items.json: {e}"))?;
    let sherds: Vec<(String, String)> = wares.iter().filter_map(|(n, c)| Some((bare(n).to_string(), bare(c["minecraft:provides_pottery_pattern"].as_str()?).to_string()))).collect();
    pack.wares = crate::wares::lines(&zip, &wares, &sherds);
    crate::facts::prepare(&data, crate::wares::enchants(&zip));
    // The colours of a map: none first, and the two that a map to a structure is drawn in.
    pack.colors = vec![0, 0xd87f33, 0x664c33];
    let bytes = std::fs::read(prepared.join("facts.json")).map_err(|e| format!("facts.json: {e}"))?;
    let (registry, _) = horizon_world::registry::BlockRegistry::from_facts_json_bytes(&bytes).map_err(|e| format!("facts.json: {e}"))?;
    let mut all: Vec<(String, [f32; 2], bool)> = Vec::new();
    for (i, s) in table("gameplay-facts.json")?["states"].as_array().into_iter().flatten().enumerate() {
        let state = registry.state(horizon_world::registry::BlockStateId(i as u32)).ok_or("the facts are not of these blocks")?;
        let name = bare(&state.name);
        if all.last().is_none_or(|b| b.0 != name) {
            all.push((name.into(), ["hardness", "explosion_resistance"].map(|k| s[k].as_f64().unwrap_or(0.0) as f32), s["requires_tool"] == true));
        }
        let rgb = s["map_color"].as_u64().unwrap_or(0) as u32;
        let at = pack.colors.iter().position(|c| *c == rgb).unwrap_or_else(|| {
            pack.colors.push(rgb);
            pack.colors.len() - 1
        });
        pack.tints.push(at as u8);
    }
    pack.facts = facts(&data, &all);
    pack.tabs = crate::facts::tabs(&table("creative-inventory.json")?);
    // Every item, in the game's own order as far as that goes.
    let mut known: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let rest = zip.names().filter_map(|n| n.strip_prefix("assets/minecraft/items/")?.strip_suffix(".json")).map(String::from).collect::<std::collections::BTreeSet<_>>();
    for n in pack.tabs.iter().flat_map(|t| &t.2).map(|n| n.split('|').next().unwrap_or(n).to_string()).chain(rest) {
        if seen.insert(n.clone()) {
            known.push(n);
        }
    }
    let book = cookbook(&data, &known);
    (pack.sets, pack.recipes, pack.cooking) = (book.sets, book.recipes, book.cooking);
    pack.chests = chests(&data);
    (pack.bargains, pack.counts) = crate::facts::bargains(&data, &zip);
    pack.spoils = Species::ALL.iter().map(|s| spoils(&data, s.name())).collect();
    pack.biomes = biomes(&data, &zip);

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
    let at;
    (pack.sheet, at) = sheet.lay()?;
    let singles = pack.pictures.iter_mut().chain(&mut pack.cracks).chain(pack.bits.iter_mut().flatten());
    let named = pack.items.iter_mut().chain(&mut pack.flat).chain(&mut pack.named).map(|i| &mut i.1).chain(pack.skins.iter_mut().map(|s| &mut s.1));
    for p in singles.chain(named) {
        [p.0, p.1] = at[p.0 as usize];
    }
    Ok(pack)
}

/// Pictures that are asked for by the game's own names for them.
fn named(zip: &Zip) -> Vec<String> {
    let folders = ["mob_effect/", "map/", "painting/", "trims/items/", "entity/banner/", "entity/decorated_pot/", "entity/fishing/", "gui/sprites/hud/heart/", "gui/sprites/container/slot/", "gui/sprites/container/anvil/", "gui/sprites/container/beacon/", "gui/sprites/container/brewing_stand/", "gui/sprites/container/bundle/", "gui/sprites/container/cartography_table/", "gui/sprites/container/enchanting_table/", "gui/sprites/container/grindstone/", "gui/sprites/container/smithing/", "gui/sprites/container/loom/", "gui/sprites/container/horse/", "gui/sprites/container/inventory/", "gui/sprites/container/creative_inventory/", "gui/container/creative_inventory/", "gui/sprites/recipe_book/", "trims/entity/humanoid/", "trims/entity/humanoid_leggings/"];
    let single = ["gui/container/anvil", "gui/container/beacon", "gui/container/brewing_stand", "gui/container/enchanting_table", "gui/container/grindstone", "gui/container/smithing", "gui/container/loom", "gui/container/cartography_table", "gui/container/horse", "gui/sprites/hud/jump_bar_background", "gui/sprites/container/slot", "gui/sprites/hud/jump_bar_progress", "gui/sprites/hud/jump_bar_cooldown", "gui/sprites/hud/food_full_hunger", "gui/sprites/hud/food_half_hunger", "gui/sprites/hud/food_empty_hunger", "gui/sprites/hud/effect_background", "gui/sprites/hud/hotbar_offhand_left", "gui/sprites/container/villager/discount_strikethrough", "gui/book", "gui/recipe_book", "gui/sprites/container/slot_highlight_back", "gui/sprites/container/slot_highlight_front", "gui/sprites/icon/search", "gui/sprites/widget/text_field", "gui/sprites/widget/text_field_highlighted", "misc/powder_snow_outline", "misc/spyglass_scope", "misc/pumpkinblur", "entity/beacon/beacon_beam", "entity/projectiles/arrow_spectral", "entity/projectiles/arrow_tipped", "font/ascii", "font/ascii_sga", "block/birch_planks", "block/item_frame", "block/glow_item_frame"];
    // An item's picture is here only where the item has more than one.
    let item = |n: &str| {
        let layered = ["_overlay", "_markings", "_head", "_base", "_spear_in_hand"].iter().any(|e| n.ends_with(e)) || n.starts_with("leather_") || matches!(n, "potion" | "splash_potion" | "lingering_potion" | "filled_map" | "firework_star" | "wolf_armor" | "fishing_rod_cast");
        layered || ["compass_", "clock_", "recovery_compass_", "bow_pulling_", "crossbow_", "elytra_"].iter().any(|s| n.starts_with(s))
    };
    let all = zip.names().filter_map(|n| n.strip_prefix("assets/minecraft/textures/")?.strip_suffix(".png"));
    let mut out: Vec<String> = all.filter(|n| folders.iter().any(|f| n.starts_with(f)) || single.contains(n) || n.strip_prefix("item/").is_some_and(item)).map(str::to_string).collect();
    out.sort_unstable();
    out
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
        if name == "shield" {
            // It has a shape instead of a picture: its front, made small.
            let front = (self.read)("entity/shield/shield_base_nopattern").ok()?.cut(1, 1, 12, 22);
            let mut out = Image { w: 16, h: 16, px: vec![[0; 4]; 256] };
            for (x, y) in (0..10).flat_map(|x| (0..16).map(move |y| (x, y))) {
                out.px[y * 16 + x + 3] = front.px[y * 22 / 16 * 12 + x * 12 / 10];
            }
            return Some(out);
        }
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
    fn views(&self, name: &str, usual: [View; PLACES]) -> [View; PLACES] {
        let item = self.data.json(&format!("assets/minecraft/items/{name}.json"));
        let Some(first) = shape(&item["model"]) else { return usual };
        let mut out = usual;
        for (i, (view, place)) in out.iter_mut().zip(["gui", "firstperson_righthand", "ground", "thirdperson_righthand", "thirdperson_lefthand"]).enumerate() {
            let mut at = bare(first).to_string();
            loop {
                let model = self.data.json(&format!("assets/minecraft/models/{at}.json"));
                let mut d = &model["display"][place];
                // The left hand has what the right one has, unless it says otherwise.
                if i == Where::ThirdLeft as usize && !d.is_object() {
                    d = &model["display"]["thirdperson_righthand"];
                }
                if d.is_object() {
                    let three = |k: &str, or: f64| -> [f32; 3] { std::array::from_fn(|i| d[k][i].as_f64().unwrap_or(or) as f32) };
                    *view = View { turn: three("rotation", 0.0), at: three("translation", 0.0), size: three("scale", 1.0)[0] };
                    // Chests are drawn here as blocks that look north, by the game as models that look south.
                    if name.ends_with("chest") && i != Where::Ground as usize {
                        view.turn[1] += 180.0;
                    }
                    // `ItemTransform.apply`: the left hand sees it in a mirror.
                    if i == Where::ThirdLeft as usize {
                        view.turn = [view.turn[0], -view.turn[1], -view.turn[2]];
                        view.at[0] = -view.at[0];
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
    // What looks otherwise in the hand than in the bag: the bag's picture.
    if v["property"] == "minecraft:display_context" && let Some(c) = v["cases"].as_array().into_iter().flatten().find(|c| c["when"].as_array().is_some_and(|w| w.iter().any(|w| w == "gui"))) {
        return plain_model(&c["model"]);
    }
    ["fallback", "on_false"].iter().find_map(|k| plain_model(&v[*k])).or_else(|| plain_model(&v["entries"][0]["model"])).or_else(|| plain_model(&v["cases"][0]["model"])).or_else(|| plain_model(&v["models"][0]))
}

/// The models mobs are drawn with, and the skins on them: the largest first, so that they lie close together.
fn dressed(models: &Value, read: Read, sheet: &mut Sheet, pack: &mut Pack) -> Result<(), String> {
    let mut skins: HashMap<&str, (Image, [usize; 2])> = HashMap::new();
    let all = horizon_vita_core::looks::wardrobe();
    for (name, worn) in &all {
        let root = &models[format!("minecraft:{name}")];
        if !root.is_object() {
            return Err(format!("no model {name}"));
        }
        let mut size = [0; 2];
        for skin in worn {
            if !skins.contains_key(skin.as_str()) {
                skins.insert(skin, (read(&format!("entity/{skin}"))?, [0; 2]));
            }
            let i = &skins[skin.as_str()].0;
            if size != [0; 2] && size != [i.w, i.h] {
                return Err(format!("the skins of {name} are not of one size"));
            }
            size = [i.w, i.h];
        }
        let mut parts = Vec::new();
        let seen = |lo: [usize; 2], hi: [usize; 2]| worn.iter().any(|s| (lo[1]..hi[1].min(size[1])).any(|y| (lo[0]..hi[0].min(size[0])).any(|x| skins[s.as_str()].0.px[y * size[0] + x][3] > 25)));
        let mut used = [0; 2];
        grown(root, "root", None, size, &seen, &mut used, &mut parts)?;
        for skin in worn {
            let u = &mut skins.get_mut(skin.as_str()).expect("it was just read").1;
            *u = [u[0].max(used[0]), u[1].max(used[1])];
        }
        pack.models.push(Model { key: key(name), parts });
    }
    pack.models.sort_by_key(|m| m.key);
    let mut all: Vec<_> = skins.into_iter().collect();
    all.sort_by_key(|(name, (_, used))| (std::cmp::Reverse(used[1]), std::cmp::Reverse(used[0]), *name));
    for (name, (image, [w, h])) in all {
        pack.skins.push((key(name), sheet.put(&image.cut(0, 0, w, h))?));
    }
    pack.skins.sort_by_key(|s| s.0);
    Ok(())
}
/// A part and all that hangs on it.
fn grown(v: &Value, name: &str, parent: Option<u8>, size: [usize; 2], seen: &dyn Fn([usize; 2], [usize; 2]) -> bool, used: &mut [usize; 2], out: &mut Vec<Part>) -> Result<(), String> {
    let float = |v: &Value| v.as_f64().unwrap_or(0.0) as f32;
    let mut cubes: Vec<Cube> = Vec::new();
    // The game has its boxes as faces, one box after the other.
    let mut open: Vec<([[f32; 3]; 4], Face)> = Vec::new();
    let mut close = |open: &mut Vec<([[f32; 3]; 4], Face)>| {
        if open.is_empty() {
            return;
        }
        let at = |f: fn(f32, f32) -> f32, from: f32| -> [f32; 3] { std::array::from_fn(|i| open.iter().flat_map(|p| p.0).map(|c| c[i]).fold(from, f)) };
        let (lo, hi) = (at(f32::min, f32::MAX), at(f32::max, f32::MIN));
        let faces = open.drain(..).map(|(p, mut f)| {
            f.corners = p.map(|c| (0..3).map(|i| ((c[i] - lo[i] > (hi[i] - lo[i]) / 2.0) as u8) << i).sum());
            f
        });
        let faces: Vec<Face> = faces.collect();
        cubes.push(Cube { lo, hi, faces });
    };
    let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    for (q, n) in list("polygons").iter().zip(list("normals")) {
        let mut points: [([f32; 3], [f32; 2]); 4] = std::array::from_fn(|i| (std::array::from_fn(|k| float(&q[i][k])), [float(&q[i][3]), float(&q[i][4])]));
        let normal: [f32; 3] = std::array::from_fn(|i| float(&n[i]));
        let axis = (0..3).max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs())).unwrap();
        let dir = [4, 0, 2][axis] + (normal[axis] > 0.0) as u8;
        // Counter-clockwise from outside.
        let p = points.map(|p| p.0);
        let edge = |a: usize, b: usize| -> [f32; 3] { std::array::from_fn(|i| p[b][i] - p[a][i]) };
        let (a, b) = (edge(0, 1), edge(1, 2));
        let cross = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        if cross[axis] * normal[axis] < 0.0 {
            points.reverse();
        }
        let uv = points.map(|p| [0, 1].map(|i| (p.1[i] * size[i] as f32 * 16.0).round().max(0.0) as u16));
        let p = points.map(|p| p.0);
        let fits = open.iter().all(|o| o.1.dir != dir) && (0..3).all(|i| {
            let mut all: Vec<f32> = open.iter().flat_map(|o| o.0).chain(p).map(|c| c[i]).collect();
            all.sort_by(f32::total_cmp);
            all.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
            all.len() <= 2
        });
        if !fits {
            close(&mut open);
        }
        open.push((p, Face { corners: [0; 4], uv, dir }));
    }
    close(&mut open);
    for c in &mut cubes {
        let (lo, hi) = (c.lo, c.hi);
        c.faces.retain(|f| {
            let edge = |i: usize| (f.uv.iter().map(|u| u[i]).min().unwrap_or(0) as usize / 16, (f.uv.iter().map(|u| u[i]).max().unwrap_or(0) as usize).div_ceil(16));
            let ((x0, x1), (y0, y1)) = (edge(0), edge(1));
            // Faces no wider than nothing, and those with nothing on them, are not worth drawing.
            let flat = (0..3).filter(|&i| hi[i] - lo[i] < 1e-3).any(|i| i != [1, 1, 2, 2, 0, 0][f.dir as usize]);
            let keep = !flat && x1 > x0 && y1 > y0 && seen([x0, y0], [x1, y1]);
            if keep {
                *used = [used[0].max(x1.min(size[0])), used[1].max(y1.min(size[1]))];
            }
            keep
        });
    }
    cubes.retain(|c| !c.faces.is_empty());
    let me = u8::try_from(out.len()).map_err(|_| "a model of too many parts")?;
    out.push(Part { key: key(name), parent, pose: std::array::from_fn(|i| float(&v["pose"][i])), cubes });
    for (name, child) in v["children"].as_object().into_iter().flatten() {
        grown(child, name, Some(me), size, seen, used, out)?;
    }
    Ok(())
}
fn motions(v: &Value) -> Result<Vec<Motion>, String> {
    let three = |v: &Value| -> [f32; 3] { std::array::from_fn(|i| v[i].as_f64().unwrap_or(0.0) as f32) };
    let mut out = Vec::new();
    for (name, m) in v.as_object().ok_or("no motions")? {
        let mut channels = Vec::new();
        for (part, list) in m["bones"].as_object().into_iter().flatten() {
            for c in list.as_array().into_iter().flatten() {
                let what = match c["target"].as_str() {
                    Some("position") => 0,
                    Some("rotation") => 1,
                    Some("scale") => 2,
                    _ => return Err(format!("{name}: an unknown kind of motion")),
                };
                let frames = c["keyframes"].as_array().into_iter().flatten().map(|k| Still { time: k[0].as_f64().unwrap_or(0.0) as f32, from: three(&k[1]), to: three(&k[2]), smooth: k[3] == "catmullrom" }).collect();
                channels.push(Channel { part: key(part), what, frames });
            }
        }
        out.push(Motion { key: key(name), length: m["length"].as_f64().unwrap_or(0.0) as f32, looping: m["looping"] == true, channels });
    }
    out.sort_by_key(|m| m.key);
    Ok(out)
}
/// Who appears where by themselves: the `natural_mob_spawns` of each biome.
fn biomes(data: &Data, zip: &Zip) -> Vec<Biome> {
    let mut names: Vec<&str> = zip.names().filter_map(|n| n.strip_prefix("data/minecraft/worldgen/biome/")?.strip_suffix(".json")).collect();
    names.sort();
    names.into_iter().filter_map(|name| {
        let v = data.json(&format!("data/minecraft/worldgen/biome/{name}.json"));
        let mut list = Vec::new();
        for m in v["attributes"]["minecraft:gameplay/natural_mob_spawns"]["argument"]["spawns_by_category"].as_object()?.values().flat_map(|l| l.as_array().into_iter().flatten()) {
            let Some(s) = m["type"].as_str().and_then(|n| Species::by_name(bare(n))) else { continue };
            let count = &m["count"];
            let n = |k: &str| count.as_u64().or_else(|| count[k].as_u64()).unwrap_or(1) as u8;
            list.push((s as u8, m["weight"].as_u64().unwrap_or(0) as u16, n("min_inclusive"), n("max_inclusive")));
        }
        (!list.is_empty()).then(|| Biome { name: name.into(), list })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Two boxes that hang on each other: the second is seen only from the front, as the rest of its skin is clear.
    #[test]
    fn faces_become_boxes_again() {
        let face = |n: [i32; 3], c: [[i32; 3]; 4], uv: [f64; 4]| (serde_json::json!(n), serde_json::json!([[c[0][0], c[0][1], c[0][2], uv[2], uv[1]], [c[1][0], c[1][1], c[1][2], uv[0], uv[1]], [c[2][0], c[2][1], c[2][2], uv[0], uv[3]], [c[3][0], c[3][1], c[3][2], uv[2], uv[3]]]));
        let front = |x: i32| face([0, 0, -1], [[x + 4, 0, 0], [x, 0, 0], [x, 4, 0], [x + 4, 4, 0]], [0.0, 0.0, 0.25, 0.25]);
        let side = |x: i32| face([-1, 0, 0], [[x, 0, 0], [x, 0, 4], [x, 4, 4], [x, 4, 0]], [0.5, 0.0, 0.75, 0.25]);
        let node = |list: Vec<(Value, Value)>, children: Value| {
            let (n, p): (Vec<_>, Vec<_>) = list.into_iter().unzip();
            serde_json::json!({ "pose": [1, 2, 3, 0, 0, 0, 1, 1, 1], "polygons": p, "normals": n, "children": children })
        };
        let v = node(vec![front(0), side(0), front(8), side(8)], serde_json::json!({ "arm": node(vec![front(0)], serde_json::json!({})) }));
        let (mut used, mut parts) = ([0; 2], Vec::new());
        // Only the upper left quarter of a 16 by 16 skin holds anything.
        let seen = |lo: [usize; 2], _: [usize; 2]| lo[0] < 8;
        grown(&v, "root", None, [16, 16], &seen, &mut used, &mut parts).unwrap();
        assert_eq!((parts.len(), parts[0].cubes.len(), parts[1].parent, used), (2, 2, Some(0), [4, 4]));
        let c = &parts[0].cubes[1];
        assert_eq!((c.lo, c.hi, c.faces.len()), ([8.0, 0.0, 0.0], [12.0, 4.0, 4.0], 1));
        let f = &c.faces[0];
        // From outside, that is from -z with y down, the corners go round against the clock.
        let p = f.corners.map(|b| [(b & 1) as f32, (b >> 1 & 1) as f32]);
        let area: f32 = (0..4).map(|i| p[i][0] * p[(i + 1) % 4][1] - p[(i + 1) % 4][0] * p[i][1]).sum();
        assert!(f.dir == 2 && area < 0.0, "{f:?}");
        assert_eq!(f.uv.iter().flatten().max(), Some(&64));
    }
}
