//! Imports part of a Minecraft: Java Edition (or Horizon) world. Chunks are read by Horizon's own region and NBT code,
//! models and textures by its asset code from the player's own game jar. Nothing of the game is kept in this project.
use crate::atlas::{Alpha, Atlas, Texture, fast_leaves};
use horizon_assets::bake::{BlockModelTransform, ModelQuad, bake_block_model};
use horizon_assets::blockstate::{BlockStateDefinition, Condition, Variant, VariantSet};
use horizon_assets::model::{CuboidModel, Direction};
use horizon_assets::resolve::ModelLibrary;
use horizon_assets::zip::Zip;
use horizon_core::nbt::{Limits, Tag};
use horizon_core::position::ChunkPos;
use horizon_vita_core::blocks::split;
use horizon_vita_core::edit::light;
use horizon_vita_core::format::*;
use horizon_vita_core::mesh::box_quads;
use horizon_world::region::RegionFile;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

const MIN_SECTION: i32 = -4;
const SECTIONS: usize = 24;

type Properties = BTreeMap<String, String>;

pub struct Options {
    pub world: PathBuf,
    pub jar: PathBuf,
    /// In blocks; the world's spawn when absent.
    pub center: Option<(i32, i32)>,
    /// Columns each way.
    pub radius: i32,
}

fn number(t: Option<&Tag>) -> Option<i64> {
    Some(match t? {
        Tag::Byte(v) => *v as i64,
        Tag::Short(v) => *v as i64,
        Tag::Int(v) => *v as i64,
        Tag::Long(v) => *v,
        _ => return None,
    })
}
fn text(t: Option<&Tag>) -> Option<String> {
    match t? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}
fn list(t: Option<&Tag>) -> &[Tag] {
    match t {
        Some(Tag::List(l)) => l,
        _ => &[],
    }
}
fn bare(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

/// A palette entry: a plain name, `id` and `properties`, or the capitalised names of older versions.
fn state_of(t: &Tag) -> (String, Properties) {
    if let Some(name) = text(Some(t)) {
        return (name, Properties::new());
    }
    let name = text(t.get("id")).or_else(|| text(t.get("Name"))).unwrap_or_else(|| "minecraft:air".into());
    let properties = match t.get("properties").or_else(|| t.get("Properties")) {
        Some(Tag::Compound(c)) => c.iter().filter_map(|(k, v)| Some((k.to_string_lossy(), text(Some(v))?))).collect(),
        _ => Properties::new(),
    };
    (name, properties)
}

/// Palette indices from their packed longs; entries never cross from one long to the next.
fn unpack(data: Option<&Tag>, palette: usize, entries: usize, min_bits: usize) -> Vec<usize> {
    let bits = (palette.max(1).next_power_of_two().ilog2() as usize).max(min_bits);
    let Some(Tag::LongArray(longs)) = data else { return vec![0; entries] };
    if palette < 2 {
        return vec![0; entries];
    }
    let per = 64 / bits;
    (0..entries).map(|i| longs.get(i / per).map_or(0, |&l| (l as u64 >> (i % per * bits)) as usize & ((1 << bits) - 1))).collect()
}

struct Blocks {
    jar: Zip,
    /// The green baked into the sides of grass blocks: a second layer there would cost every hillside its speed.
    turf: [u8; 3],
    models: ModelLibrary,
    atlas: Atlas,
    states: Vec<State>,
    ids: HashMap<(String, Properties), u16>,
    groups: HashMap<String, u16>,
    definitions: HashMap<String, Option<BlockStateDefinition>>,
    unknown: Vec<String>,
}

const WATER: u16 = u16::MAX;
const LAVA: u16 = u16::MAX - 1;

impl Blocks {
    fn open(jar: &Path) -> Result<Self, String> {
        let jar = Zip::open(jar).map_err(|e| format!("{}: {e}", jar.display()))?;
        let mut models = BTreeMap::new();
        let names: Vec<String> = jar.names().filter(|n| n.starts_with("assets/minecraft/models/block/") && n.ends_with(".json")).map(Into::into).collect();
        for name in names {
            let json = jar.read(&name).map_err(|e| e.to_string())?;
            let id = format!("minecraft:{}", &name["assets/minecraft/models/".len()..name.len() - 5]);
            match CuboidModel::from_json(&String::from_utf8_lossy(&json)) {
                Ok(m) => {
                    models.insert(id, m);
                }
                Err(e) => eprintln!("model {id} skipped: {e}"),
            }
        }
        if models.is_empty() {
            return Err("this jar holds no block models; give the game's client jar (versions/<version>/<version>.jar)".into());
        }
        Ok(Self {
            jar,
            turf: [145, 189, 89],
            models: ModelLibrary::new(models).map_err(|e| e.to_string())?,
            atlas: Atlas::default(),
            states: vec![State { name: "air".into(), ..Default::default() }],
            ids: HashMap::new(),
            groups: HashMap::new(),
            definitions: HashMap::new(),
            unknown: Vec::new(),
        })
    }

    fn id(&mut self, key: (String, Properties)) -> Result<u16, String> {
        if let Some(&id) = self.ids.get(&key) {
            return Ok(id);
        }
        let name = bare(&key.0).to_string();
        let id = if matches!(name.as_str(), "air" | "cave_air" | "void_air" | "light" | "barrier" | "structure_void") {
            0
        } else {
            let mut state = self.state(&name, &key.1);
            state.opacity = if state.is(OPAQUE) { 15 } else if state.is(FLUID) || name.ends_with("leaves") { 1 } else { 0 };
            state.glow = glow(&name, &key.1);
            let properties: Vec<String> = key.1.iter().map(|(k, v)| format!("{k}={v}")).collect();
            state.name = if properties.is_empty() { name } else { format!("{name}[{}]", properties.join(",")) };
            self.states.push(state);
            u16::try_from(self.states.len() - 1).map_err(|_| "over 65535 block states")?
        };
        self.ids.insert(key, id);
        Ok(id)
    }

    /// Adds what a player builds with and what water needs to run, whether or not the land holds any. `full` gives the
    /// states all the properties the game's own worlds have.
    fn more(&mut self, full: bool) -> Result<(), String> {
        let add = |b: &mut Self, name: &str, p: &[(&str, &str)]| b.id((format!("minecraft:{name}"), p.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()));
        for (name, mut p) in building(&self.jar, &Order::read(&self.jar)) {
            if full {
                p.extend(match name.as_str() {
                    n if n.ends_with("_slab") => vec![("waterlogged", "false")],
                    n if n.ends_with("_stairs") => vec![("shape", "straight"), ("waterlogged", "false")],
                    n if n.ends_with("_leaves") => vec![("distance", "7"), ("persistent", "true"), ("waterlogged", "false")],
                    "grass_block" | "podzol" | "mycelium" => vec![("snowy", "false")],
                    _ => vec![],
                });
            }
            add(self, &name, &p)?;
        }
        for level in ["0", "1", "2", "3", "4", "5", "6", "7", "8"] {
            add(self, "water", &[("level", level)])?;
        }
        Ok(())
    }

    fn texture(&mut self, sprite: &str, tint: Option<[u8; 3]>) -> u16 {
        let key = format!("{sprite}{tint:?}");
        let (jar, turf) = (&self.jar, self.turf);
        self.atlas.tile(&key, || {
            let (space, path) = sprite.split_once(':').unwrap_or(("minecraft", sprite));
            let bytes = jar.read(&format!("assets/{space}/textures/{path}.png")).unwrap_or_default();
            let mut t = first_frame(&bytes).unwrap_or_else(|| std::array::from_fn(|i| if (i % 16 / 8 + i / 128) % 2 == 0 { [248, 0, 248, 255] } else { [0, 0, 0, 255] }));
            if let Some(c) = tint {
                t.iter_mut().for_each(|p| (0..3).for_each(|i| p[i] = (p[i] as u32 * c[i] as u32 / 255) as u8));
            }
            if path == "block/grass_block_side"
                && let Some(over) = jar.read("assets/minecraft/textures/block/grass_block_side_overlay.png").ok().and_then(|b| first_frame(&b))
            {
                for (p, o) in t.iter_mut().zip(over).filter(|(_, o)| o[3] > 127) {
                    (0..3).for_each(|i| p[i] = (o[i] as u32 * turf[i] as u32 / 255) as u8);
                }
            }
            if path.ends_with("leaves") { fast_leaves(t) } else { t }
        })
    }

    fn state(&mut self, name: &str, properties: &Properties) -> State {
        let next = self.groups.len() as u16;
        let group = *self.groups.entry(name.into()).or_insert(next);
        let wet = matches!(name, "water" | "bubble_column" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass") || (properties.get("waterlogged").is_some_and(|v| v == "true"));
        let fluid = |b: &mut Self, sprite: &str, tint| {
            let t = b.texture(sprite, None);
            box_quads([0, 0, 0, 32, 32, 32], [t; 6], [tint; 6])
        };
        if name == "lava" {
            let level = properties.get("level").and_then(|l| l.parse().ok()).unwrap_or(0);
            let mut quads = fluid(self, "minecraft:block/lava_still", 0);
            quads.iter_mut().for_each(|q| q.shade = 0);
            return State { flags: FLUID | CULL_SAME, group: LAVA, fluid_height: surface(level), quads, boxes: vec![], ..Default::default() };
        }
        let (mut quads, mut boxes) = self.model(name, properties);
        if quads.is_empty() && name.contains("chest") {
            // Chests are drawn by code in the game, not by a model.
            let t = self.texture("minecraft:block/oak_planks", None);
            quads = box_quads([2, 0, 2, 30, 28, 30], [t; 6], [0; 6]);
            boxes = vec![[2, 0, 2, 30, 28, 30]];
        }
        if quads.is_empty() && !matches!(name, "water" | "bubble_column") && !self.unknown.iter().any(|u| u == name) {
            self.unknown.push(name.into());
        }
        let full = (0..6u8).all(|d| quads.iter().any(|q| q.cull == d && q.dir == d && covers(q)));
        if passable(name) && !full || quads.iter().all(|q| q.dir == 6) {
            boxes.clear();
        } else if name.ends_with("_fence") || name.ends_with("_wall") || name.ends_with("fence_gate") {
            if properties.get("open").is_some_and(|v| v == "true") {
                boxes.clear();
            }
            boxes.iter_mut().for_each(|b| b[4] = 48);
        }
        if wet {
            let level = if name == "water" { properties.get("level").and_then(|l| l.parse().ok()).unwrap_or(0) } else { 0 };
            let mut all = fluid(self, "minecraft:block/water_still", 3);
            all.append(&mut quads);
            return State { flags: FLUID | TRANSLUCENT | CULL_SAME, group: WATER, fluid_height: surface(level), quads: all, boxes, ..Default::default() };
        }
        let alpha = |a: Alpha| quads.iter().any(|q| self.atlas.alpha(q.tile) == a);
        let mut flags = 0;
        if alpha(Alpha::Blended) {
            flags |= TRANSLUCENT;
        } else if alpha(Alpha::Holes) {
            flags |= CUTOUT;
        }
        if full && flags == 0 && !name.ends_with("leaves") {
            flags = OPAQUE;
        } else if full {
            flags |= CULL_SAME;
        }
        State { flags, group, quads, boxes, ..Default::default() }
    }

    /// The quads and collision boxes of a state's models, taking the first of any random choice.
    fn model(&mut self, name: &str, properties: &Properties) -> (Vec<Quad>, Vec<[i16; 6]>) {
        let jar = &self.jar;
        let definition = self.definitions.entry(name.into()).or_insert_with(|| {
            let json = jar.read(&format!("assets/minecraft/blockstates/{name}.json")).ok()?;
            BlockStateDefinition::from_json(&String::from_utf8_lossy(&json)).map_err(|e| eprintln!("blockstate {name}: {e}")).ok()
        });
        let Some(definition) = definition else { return Default::default() };
        // What a name leaves out is as it is when a block is put down.
        let mut all = properties.clone();
        for (k, v) in [("axis", "y"), ("shape", "straight"), ("waterlogged", "false"), ("snowy", "false"), ("lit", "false"), ("stage", "0")] {
            all.entry(k.into()).or_insert_with(|| v.into());
        }
        let chosen: Vec<Variant> = select(definition, &all);
        let (mut quads, mut boxes) = (Vec::new(), Vec::new());
        for v in chosen {
            let id = if v.model.contains(':') { v.model.clone() } else { format!("minecraft:{}", v.model) };
            let turn = BlockModelTransform::new(v.rotations, v.uv_lock);
            let Ok(model) = self.models.resolve(&id) else { continue };
            match bake_block_model(&model, turn) {
                Ok(baked) => quads.extend(baked.iter().filter(|q| !q.material.sprite.ends_with("grass_block_side_overlay")).map(|q| self.quad(name, properties, q))),
                Err(e) => eprintln!("model {id}: {e}"),
            }
            let rows = turn.matrix_rows();
            for e in model.elements().iter().flatten().filter(|e| e.rotation.is_none()) {
                let corner = |p: [f32; 3]| -> [f32; 3] {
                    // The turn is about the block's middle.
                    let p = p.map(|v| v / 16.0 - 0.5);
                    std::array::from_fn(|r| rows[r][0] * p[0] + rows[r][1] * p[1] + rows[r][2] * p[2] + rows[r][3] + 0.5)
                };
                let (a, b) = (corner(e.from), corner(e.to));
                boxes.push(std::array::from_fn(|i| {
                    let v = if i < 3 { a[i].min(b[i]) } else { a[i - 3].max(b[i - 3]) };
                    (v * UNITS as f32).round().clamp(-16.0, 48.0) as i16
                }));
            }
        }
        if boxes.len() > 6 {
            let all = boxes.iter().skip(1).fold(boxes[0], |a: [i16; 6], b| std::array::from_fn(|i| if i < 3 { a[i].min(b[i]) } else { a[i].max(b[i]) }));
            boxes = vec![all];
        }
        (quads, boxes)
    }

    fn quad(&mut self, name: &str, properties: &Properties, q: &ModelQuad) -> Quad {
        let direction = |d: Direction| Direction::ALL.iter().position(|&a| a == d).unwrap() as u8;
        let (tint, fixed) = if q.tint_index < 0 { (0, None) } else { tint(name, properties) };
        let pos = q.positions.map(|p| p.map(|v| (v * UNITS as f32).round().clamp(-512.0, 512.0) as i16));
        // Faces that lie along no axis take no direction, so that they are never culled by it.
        let d = direction(q.facing);
        let axis = [1, 1, 2, 2, 0, 0][d as usize];
        let flat = q.positions.iter().all(|p| (p[axis] - q.positions[0][axis]).abs() < 1e-3);
        Quad {
            pos,
            uv: q.uv.map(|c| c.map(|v| (v * 128.0).round().clamp(0.0, 128.0) as u8)),
            tile: self.texture(&q.material.sprite, fixed),
            cull: q.cull.map_or(6, direction),
            dir: if flat { d } else { 6 },
            tint,
            shade: (q.shade && flat) as u8,
        }
    }
}

/// The order the game's own list of blocks has.
pub struct Order(Vec<String>);
impl Order {
    pub fn read(jar: &Zip) -> Self {
        Self(crate::classfile::fields(jar, "net/minecraft/world/level/block/Blocks").iter().map(|f| f.to_lowercase()).collect())
    }
    /// Dyed blocks share an entry, called by what follows the colour.
    fn of(&self, name: &str) -> (usize, usize) {
        const DYES: [&str; 16] = ["white", "light_gray", "gray", "black", "brown", "red", "orange", "yellow", "lime", "green", "cyan", "light_blue", "blue", "purple", "magenta", "pink"];
        let find = |n: &str| self.0.iter().position(|f| f == n);
        if let Some(i) = find(name) {
            return (i, 0);
        }
        let dyed = DYES.iter().enumerate().filter_map(|(i, d)| Some((i, name.strip_prefix(d)?.strip_prefix('_')?))).find_map(|(i, rest)| Some((find(rest).or_else(|| find(&format!("dyed_{rest}")))?, i)));
        dyed.unwrap_or((self.0.len(), 0))
    }
}
/// Every block one can build with so far, with the properties that matter: whole blocks, logs, slabs, stairs, plants
/// and what turns its front. Left out are those that do nothing without rules this client does not have yet (doors,
/// fences, chests), and the game's inner ones.
pub fn building(jar: &Zip, order: &Order) -> Vec<(String, Vec<(&'static str, &'static str)>)> {
    const OUT: [&str; 47] = ["air", "infested_", "potted_", "wall_", "_banner", "shulker_box", "chest", "_head", "_skull", "fan", "test_", "structure_void", "command", "portal", "gateway", "kelp", "seagrass", "bubble_column", "lava", "water", "cauldron", "golem", "waxed_", "piston", "frogspawn", "vines", "spawner", "conduit", "pot", "heavy_core", "barrier", "lily_pad", "spore_blossom", "hanging_roots", "powder_snow", "chain", "bamboo_sapling", "petrified", "suspicious", "creaking", "end_rod", "candle", "sulfur_spike", "light", "jigsaw", "budding", "reinforced"];
    const SIDES: [&str; 4] = ["north", "east", "south", "west"];
    let mut names: Vec<String> = jar.names().filter_map(|n| n.strip_prefix("assets/minecraft/blockstates/")?.strip_suffix(".json").map(Into::into)).collect();
    names.retain(|n| {
        let kept = n.starts_with("light_") || n.ends_with("_lightning_rod");
        !OUT.iter().any(|o| *o != "light" && n.contains(o) || n == o) || kept && !OUT.iter().any(|o| *o != "light" && n.contains(o)) || n == "potent_sulfur"
    });
    names.sort_by_cached_key(|n| (order.of(n), n.clone()));
    let mut out = Vec::new();
    for name in names {
        let Some(json) = jar.read(&format!("assets/minecraft/blockstates/{name}.json")).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { continue };
        let Some(variants) = json["variants"].as_object() else { continue };
        let mut keys: Vec<&str> = variants.keys().flat_map(|k| k.split(',')).filter_map(|p| p.split_once('=')).map(|p| p.0).collect();
        keys.sort_unstable();
        keys.dedup();
        let turns = name.ends_with("glazed_terracotta") || matches!(name.as_str(), "carved_pumpkin" | "jack_o_lantern" | "loom" | "furnace" | "blast_furnace" | "smoker" | "stonecutter");
        match keys[..] {
            [] | ["snowy"] => out.push((name, vec![])),
            ["axis"] => out.extend(["y", "x", "z"].map(|a| (name.clone(), vec![("axis", a)]))),
            ["type"] if name.ends_with("_slab") => out.extend(["bottom", "top"].map(|t| (name.clone(), vec![("type", t)]))),
            ["facing", "half", "shape"] => out.extend(["bottom", "top"].iter().flat_map(|h| SIDES.map(|f| (name.clone(), vec![("facing", f), ("half", *h)])))),
            ["facing"] if turns => out.extend(SIDES.map(|f| (name.clone(), vec![("facing", f)]))),
            ["facing", "lit"] if turns => out.extend(SIDES.map(|f| (name.clone(), vec![("facing", f), ("lit", "false")]))),
            _ => {}
        }
    }
    out
}

/// Gives the states of a world made without the game its looks, names and order staying as they are, and adds
/// everything to build with.
pub fn dress(jar: &Path, states: &[State], turf: [u8; 3]) -> Result<(Vec<State>, Vec<u8>, u32), String> {
    let mut b = Blocks::open(jar)?;
    b.turf = turf;
    for (i, s) in states.iter().enumerate().skip(1) {
        let (name, properties) = split(&s.name);
        let properties = properties.split(',').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        if b.id((format!("minecraft:{name}"), properties))? as usize != i {
            return Err(format!("{} twice", s.name));
        }
    }
    b.more(false)?;
    if !b.unknown.is_empty() {
        eprintln!("no model, so not drawn: {}", b.unknown.join(", "));
    }
    let (atlas, size) = b.atlas.image()?;
    Ok((b.states, atlas, size))
}

fn select(d: &BlockStateDefinition, state: &Properties) -> Vec<Variant> {
    let first = |v: &VariantSet| match v {
        VariantSet::Single(v) => Some(v.clone()),
        VariantSet::Weighted(v) => v.first().map(|v| v.0.clone()),
    };
    for (key, set) in d.variants.iter().flatten() {
        if key.split(',').filter(|c| !c.is_empty()).all(|c| c.split_once('=').is_some_and(|(k, v)| state.get(k).is_some_and(|s| s == v))) {
            return first(set).into_iter().collect();
        }
    }
    fn holds(c: &Condition, s: &Properties) -> bool {
        match c {
            Condition::Or(l) => l.iter().any(|c| holds(c, s)),
            Condition::And(l) => l.iter().all(|c| holds(c, s)),
            Condition::Properties(p) => p.iter().all(|(k, terms)| s.get(k).is_some_and(|v| terms.iter().any(|t| (*v == t.value) != t.negated))),
        }
    }
    d.multipart.iter().flatten().filter(|s| s.condition.as_ref().is_none_or(|c| holds(c, state))).filter_map(|s| first(&s.variant)).collect()
}

/// Whether a quad fills its side of the block.
fn covers(q: &Quad) -> bool {
    (0..3).filter(|&a| a != [1, 1, 2, 2, 0, 0][q.dir as usize]).all(|a| q.pos.iter().any(|p| p[a] == 0) && q.pos.iter().any(|p| p[a] == UNITS))
}
/// The height of a liquid's surface from its `level`.
fn surface(level: i32) -> u8 {
    if level == 0 || level >= 8 { 28 } else { ((8 - level) * 32 / 9) as u8 }
}
fn passable(name: &str) -> bool {
    const PARTS: [&str; 34] = ["torch", "sapling", "flower", "tulip", "orchid", "allium", "bluet", "daisy", "poppy", "dandelion", "fern", "bush", "vine", "button", "lever", "rail", "sign", "banner", "pressure_plate", "redstone_wire", "tripwire", "kelp", "seagrass", "sugar_cane", "wheat", "carrots", "potatoes", "beetroots", "fire", "portal", "coral_fan", "roots", "sprouts", "mushroom"];
    (PARTS.iter().any(|p| name.contains(p)) && !name.contains("mushroom_block") && !name.contains("azalea") && !name.contains("mushroom_stem") && !name.starts_with("potted")) || matches!(name, "bush" | "short_grass" | "tall_grass" | "short_dry_grass" | "tall_dry_grass" | "cobweb" | "leaf_litter" | "pink_petals" | "wildflowers" | "glow_lichen" | "snow" | "string" | "cave_vines")
}
fn tint(name: &str, properties: &Properties) -> (u8, Option<[u8; 3]>) {
    match name {
        "birch_leaves" => (0, Some([0x80, 0xa7, 0x55])),
        "spruce_leaves" => (0, Some([0x61, 0x99, 0x61])),
        "lily_pad" => (0, Some([0x20, 0x80, 0x30])),
        "redstone_wire" => {
            let p = properties.get("power").and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
            (0, Some([(76 + p * 11).min(255) as u8, 0, 0]))
        }
        "attached_melon_stem" | "attached_pumpkin_stem" => (0, Some([0xe0, 0xc7, 0x1c])),
        "melon_stem" | "pumpkin_stem" => (0, Some([0x60, 0xb0, 0x20])),
        "water_cauldron" => (3, None),
        _ if name.ends_with("leaves") || name == "vine" => (2, None),
        _ => (1, None),
    }
}
/// Only used to light worlds saved without light.
fn glow(name: &str, properties: &Properties) -> u8 {
    match name {
        "lava" | "glowstone" | "sea_lantern" | "lantern" | "jack_o_lantern" | "shroomlight" | "fire" | "campfire" | "beacon" => 15,
        "torch" | "wall_torch" | "end_rod" => 14,
        "soul_torch" | "soul_wall_torch" | "soul_lantern" | "soul_fire" => 10,
        "redstone_lamp" if properties.get("lit").is_some_and(|v| v == "true") => 15,
        "magma_block" => 3,
        _ => 0,
    }
}

pub fn picture(bytes: &[u8]) -> Option<(usize, usize, Vec<[u8; 4]>)> {
    let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
    d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut r = d.read_info().ok()?;
    let mut px = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut px).ok()?;
    let n = info.color_type.samples();
    let out = px[..info.buffer_size()].chunks_exact(n).map(|p| if n < 3 { [p[0], p[0], p[0], p[n - 1]] } else { [p[0], p[1], p[2], p[3]] }).collect();
    Some((info.width as usize, info.height as usize, out))
}
/// The first square of a texture, whatever its size, as 16×16.
fn first_frame(bytes: &[u8]) -> Option<Texture> {
    let (w, h, px) = picture(bytes)?;
    let side = w.min(h);
    Some(std::array::from_fn(|i| px[i / 16 * side / 16 * w + i % 16 * side / 16]))
}

struct Biomes {
    grass: Option<(usize, usize, Vec<[u8; 4]>)>,
    foliage: Option<(usize, usize, Vec<[u8; 4]>)>,
    known: HashMap<String, Tint>,
}
impl Biomes {
    fn tint(&mut self, jar: &Zip, name: &str) -> Tint {
        if let Some(t) = self.known.get(name) {
            return *t;
        }
        let json: serde_json::Value = jar.read(&format!("data/minecraft/worldgen/biome/{}.json", bare(name))).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let (heat, rain) = (json["temperature"].as_f64().unwrap_or(0.8).clamp(0.0, 1.0), json["downfall"].as_f64().unwrap_or(0.4).clamp(0.0, 1.0) * json["temperature"].as_f64().unwrap_or(0.8).clamp(0.0, 1.0));
        let from_map = |m: &Option<(usize, usize, Vec<[u8; 4]>)>, or: [u8; 3]| {
            m.as_ref().filter(|m| m.0 == 256 && m.1 == 256).map_or(or, |m| {
                let p = m.2[((1.0 - rain) * 255.0) as usize * 256 + ((1.0 - heat) * 255.0) as usize];
                [p[0], p[1], p[2]]
            })
        };
        let split = |v: u32| [(v >> 16) as u8, (v >> 8) as u8, v as u8];
        let given = |key: &str| {
            let v = &json["effects"][key];
            v.as_i64().map(|v| v as u32).or_else(|| u32::from_str_radix(v.as_str()?.trim_start_matches('#'), 16).ok()).map(split)
        };
        let mut grass = given("grass_color").unwrap_or_else(|| from_map(&self.grass, [124, 189, 107]));
        match json["effects"]["grass_color_modifier"].as_str() {
            Some("swamp") => grass = [0x6a, 0x70, 0x39],
            Some("dark_forest") => grass = [(grass[0] as u16 + 0x28) as u8 / 2, ((grass[1] as u16 + 0x34) / 2) as u8, ((grass[2] as u16 + 0x0a) / 2) as u8],
            _ => {}
        }
        let t = [grass, given("foliage_color").unwrap_or_else(|| from_map(&self.foliage, [72, 181, 24])), given("water_color").unwrap_or([0x3f, 0x76, 0xe4])];
        self.known.insert(name.into(), t);
        t
    }
}

fn regions(world: &Path) -> Result<PathBuf, String> {
    ["dimensions/minecraft/overworld/region", "region"].iter().map(|d| world.join(d)).find(|d| d.is_dir()).ok_or_else(|| format!("{}: no region folder; give the world's own folder", world.display()))
}

pub fn build(o: &Options) -> Result<(Header, Vec<Column>), String> {
    let folder = regions(&o.world)?;
    let mut blocks = Blocks::open(&o.jar)?;
    let map = |n: &str| blocks.jar.read(&format!("assets/minecraft/textures/colormap/{n}.png")).ok().and_then(|b| picture(&b));
    let mut biomes = Biomes { grass: map("grass"), foliage: map("foliage"), known: HashMap::new() };
    let spawn = spawn(&o.world);
    let center = o.center.or(spawn.map(|s| (s[0], s[2]))).unwrap_or((0, 0));
    let (cx, cz) = (center.0 >> 4, center.1 >> 4);
    let mut files: HashMap<(i32, i32), Option<RegionFile>> = HashMap::new();
    let (mut columns, mut dark) = (Vec::new(), 0);
    for z in cz - o.radius..=cz + o.radius {
        for x in cx - o.radius..=cx + o.radius {
            let file = files.entry((x >> 5, z >> 5)).or_insert_with(|| RegionFile::open(folder.join(format!("r.{}.{}.mca", x >> 5, z >> 5))).ok());
            let Some(file) = file else { continue };
            let root = match file.read(ChunkPos::new(x, z)).and_then(|r| r.map(|r| r.nbt(Limits::chunks())).transpose()) {
                Ok(Some(r)) => r.tag,
                Ok(None) => continue,
                Err(e) => {
                    eprintln!("chunk {x} {z} skipped: {e}");
                    continue;
                }
            };
            if text(root.get("Status")).is_some_and(|s| bare(&s) != "full") {
                continue;
            }
            let (c, lit) = column(&mut blocks, &mut biomes, &root, x, z)?;
            dark += !lit as usize;
            columns.push(c);
        }
    }
    if columns.is_empty() {
        return Err(format!("no finished chunks around {} {}; choose another --center", center.0, center.1));
    }
    blocks.more(true)?;
    if dark > 0 {
        eprintln!("{dark} chunks were saved without light; lighting the whole area anew");
        light(&mut columns, &blocks.states.iter().map(|s| (s.opacity, s.glow)).collect::<Vec<_>>());
    }
    if !blocks.unknown.is_empty() {
        eprintln!("no model, so not drawn: {}", blocks.unknown.join(", "));
    }
    let start = [center.0, spawn.map_or(0, |s| s[1]), center.1];
    let stand = columns.iter().find(|c| (c.x, c.z) == (cx, cz)).map_or(start[1] as f32, |c| {
        let solid = |y: i32| {
            let y = y - MIN_SECTION * 16;
            c.sections[y as usize / S].as_ref().is_some_and(|s| !blocks.states[s.blocks[index((start[0] & 15) as usize, y as usize % S, (start[2] & 15) as usize)] as usize].boxes.is_empty())
        };
        (MIN_SECTION * 16..(MIN_SECTION + SECTIONS as i32) * 16).rev().find(|&y| solid(y)).unwrap_or(80) as f32 + 1.0
    });
    let (atlas, atlas_size) = blocks.atlas.image()?;
    let size = o.radius as u32 * 2 + 1;
    let header = Header {
        min_section: MIN_SECTION,
        sections: SECTIONS as u32,
        min_x: cx - o.radius,
        min_z: cz - o.radius,
        size_x: size,
        size_z: size,
        spawn: [start[0] as f32 + 0.5, stand, start[2] as f32 + 0.5],
        yaw: 0.0,
        atlas_size,
        atlas,
        states: blocks.states,
        index: Vec::new(),
    };
    Ok((header, columns))
}

/// The world's spawn from `level.dat`, in either of the shapes it has had.
fn spawn(world: &Path) -> Option<[i32; 3]> {
    let bytes = std::fs::read(world.join("level.dat")).ok()?;
    let raw = horizon_world::compression::Compression::Gzip.decode(&bytes, Limits::saved().max_bytes).ok()?;
    let (root, _) = horizon_core::nbt::read_named(&raw, Limits::saved()).ok()?;
    let data = root.tag.get("Data")?;
    if let Some(Tag::IntArray(p)) = data.get("spawn").and_then(|s| s.get("pos")) {
        return p.get(..3)?.try_into().ok();
    }
    Some([number(data.get("SpawnX"))? as i32, number(data.get("SpawnY"))? as i32, number(data.get("SpawnZ"))? as i32])
}

/// A chunk as a column, and whether it came with its light.
fn column(blocks: &mut Blocks, biomes: &mut Biomes, root: &Tag, x: i32, z: i32) -> Result<(Column, bool), String> {
    let mut c = Column { x, z, sections: vec![None; SECTIONS], tints: [[[124, 189, 107], [72, 181, 24], [63, 118, 228]]; 16] };
    let lit = number(root.get("isLightOn")).unwrap_or(0) != 0;
    let mut skies: Vec<Option<Vec<u8>>> = vec![None; SECTIONS + 1];
    let mut found: Vec<Option<(Vec<String>, Vec<usize>)>> = vec![None; SECTIONS];
    for s in list(root.get("sections")) {
        let Some(at) = number(s.get("Y")).map(|y| y as i32 - MIN_SECTION) else { continue };
        let nibbles = |key: &str| match s.get(key) {
            Some(Tag::ByteArray(b)) if b.len() == 2048 => Some(b.clone()),
            _ => None,
        };
        if at == SECTIONS as i32 {
            skies[SECTIONS] = nibbles("SkyLight");
        }
        if !(0..SECTIONS as i32).contains(&at) {
            continue;
        }
        let at = at as usize;
        skies[at] = nibbles("SkyLight");
        let lamps = nibbles("BlockLight");
        if let Some(b) = s.get("block_states") {
            let palette = list(b.get("palette")).iter().map(|p| blocks.id(state_of(p))).collect::<Result<Vec<_>, _>>()?;
            if palette.iter().any(|&p| p != 0) || lamps.is_some() {
                let mut section = Section::new(0);
                for (b, i) in section.blocks.iter_mut().zip(unpack(b.get("data"), palette.len(), SECTION, 4)) {
                    *b = palette.get(i).copied().unwrap_or(0);
                }
                if let Some(l) = &lamps {
                    section.light.iter_mut().enumerate().for_each(|(i, v)| *v = l[i / 2] >> (i % 2 * 4) & 15);
                }
                c.sections[at] = Some(section);
            }
        }
        if let Some(b) = s.get("biomes") {
            let names: Vec<String> = list(b.get("palette")).iter().filter_map(|p| text(Some(p))).collect();
            // A biome to every 4×4×4 blocks, or to every block in the newest versions.
            let longs = if let Some(Tag::LongArray(l)) = b.get("data") { l.len() } else { 0 };
            let bits = (names.len().max(1).next_power_of_two().ilog2() as usize).max(1);
            let cells = if longs > 64usize.div_ceil(64 / bits) { SECTION } else { 64 };
            found[at] = Some((names, unpack(b.get("data"), palette_len(b), cells, 0)));
        }
    }
    // Sky light missing from a section is what comes down from the one above, and full above them all.
    let mut above: Option<Vec<u8>> = skies[SECTIONS].take();
    for at in (0..SECTIONS).rev() {
        if skies[at].is_none() {
            skies[at] = above.as_ref().map(|a| (0..2048).map(|i| a[i % 128]).collect());
        }
        if skies[at].is_some() {
            above = skies[at].clone();
        }
        match (&mut c.sections[at], &skies[at]) {
            (Some(s), Some(sky)) => s.light.iter_mut().enumerate().for_each(|(i, v)| *v |= (sky[i / 2] >> (i % 2 * 4) & 15) << 4),
            (Some(s), None) => s.light.iter_mut().for_each(|v| *v |= 0xf0),
            // Air that is not under open sky must be kept for its darkness.
            (empty, Some(sky)) if sky.iter().any(|&b| b != 0xff) => {
                let mut s = Section::new(0);
                s.light.iter_mut().enumerate().for_each(|(i, v)| *v = (sky[i / 2] >> (i % 2 * 4) & 15) << 4);
                *empty = Some(s);
            }
            _ => {}
        }
    }
    for (i, t) in c.tints.iter_mut().enumerate() {
        let (bx, bz) = (i % 4 * 4 + 2, i / 4 * 4 + 2);
        // The biome at the surface.
        let top = (0..SECTIONS * S).rev().find(|&y| c.sections[y / S].as_ref().is_some_and(|s| s.blocks[index(bx, y % S, bz)] != 0)).unwrap_or(0);
        if let Some((names, cells)) = &found[top / S] {
            let y = top % S;
            let cell = if cells.len() == 64 { (y / 4 * 4 + bz / 4) * 4 + bx / 4 } else { index(bx, y, bz) };
            if let Some(name) = names.get(cells[cell]) {
                *t = biomes.tint(&blocks.jar, name);
            }
        }
    }
    Ok((c, lit))
}
fn palette_len(t: &Tag) -> usize {
    list(t.get("palette")).len()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use horizon_core::nbt::NamedTag;
    use horizon_world::compression::Compression;
    use horizon_world::region::ChunkRecord;

    /// The smallest zip that holds these files, uncompressed.
    pub fn zip(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let crc = |b: &[u8]| !b.iter().fold(!0u32, |mut c, &v| {
            c ^= v as u32;
            (0..8).for_each(|_| c = (c >> 1) ^ ((c & 1) * 0xedb8_8320));
            c
        });
        let (mut out, mut directory) = (Vec::new(), Vec::new());
        for (name, data) in files {
            let at = out.len() as u32;
            let mut common = vec![20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0];
            common.extend(crc(data).to_le_bytes());
            common.extend((data.len() as u32).to_le_bytes());
            common.extend((data.len() as u32).to_le_bytes());
            common.extend((name.len() as u16).to_le_bytes());
            common.extend([0, 0]);
            out.extend(b"PK\x03\x04");
            out.extend(&common);
            out.extend(name.as_bytes());
            out.extend(data);
            directory.extend(b"PK\x01\x02\x14\0");
            directory.extend(&common);
            directory.extend([0; 10]);
            directory.extend(at.to_le_bytes());
            directory.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&directory);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((directory.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }
    fn png(color: [u8; 4]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, 16, 16);
        e.set_color(png::ColorType::Rgba);
        e.write_header().unwrap().write_image_data(&color.repeat(256)).unwrap();
        out
    }

    /// A made-up jar and a world written by Horizon's own region writer, through the whole import.
    #[test]
    fn imports_a_world() {
        let dir = std::env::temp_dir().join(format!("hvw-import-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("region")).unwrap();
        let cube = |t: &str| format!(r##"{{"textures":{{"all":"block/{t}"}},"elements":[{{"from":[0,0,0],"to":[16,16,16],"faces":{{"down":{{"texture":"#all","cullface":"down"}},"up":{{"texture":"#all","cullface":"up","tintindex":0}},"north":{{"texture":"#all","cullface":"north"}},"south":{{"texture":"#all","cullface":"south"}},"west":{{"texture":"#all","cullface":"west"}},"east":{{"texture":"#all","cullface":"east"}}}}}}]}}"##).into_bytes();
        let slab = r##"{"textures":{"all":"block/rock"},"elements":[{"from":[0,0,0],"to":[16,8,16],"faces":{"up":{"texture":"#all"}}}]}"##;
        let jar = zip(&[
            ("assets/minecraft/blockstates/rock.json", br#"{"variants":{"":{"model":"minecraft:block/rock"}}}"#.to_vec()),
            ("assets/minecraft/blockstates/half.json", br#"{"variants":{"type=top":{"model":"block/half","x":180},"type=bottom":{"model":"block/half"}}}"#.to_vec()),
            ("assets/minecraft/models/block/rock.json", cube("rock")),
            ("assets/minecraft/models/block/half.json", slab.into()),
            ("assets/minecraft/textures/block/rock.png", png([90, 100, 110, 255])),
            ("assets/minecraft/textures/block/water_still.png", png([200, 200, 200, 170])),
            ("data/minecraft/worldgen/biome/here.json", br##"{"temperature":0.5,"downfall":0.5,"effects":{"grass_color":"#102030","water_color":4159204}}"##.to_vec()),
        ]);
        std::fs::write(dir.join("game.jar"), jar).unwrap();
        let s = |v: &str| Tag::String(v.into());
        let half = Tag::compound([("id", s("minecraft:half")), ("properties", Tag::compound([("type", s("top"))]))]);
        // Rock below, then a layer of top slabs, water, air: 4 bits an entry, 16 to a long.
        let data: Vec<i64> = (0..256).map(|l| (0x1111_1111_1111_1111u64.wrapping_mul([1, 2, 3, 0][(l / 16).min(3)])) as i64).collect();
        let section = Tag::compound([
            ("Y", Tag::Byte(4)),
            ("block_states", Tag::compound([("palette", Tag::List(vec![s("minecraft:air"), s("minecraft:rock"), half, s("minecraft:water")])), ("data", Tag::LongArray(data))])),
            ("biomes", Tag::compound([("palette", Tag::List(vec![s("minecraft:here")]))])),
            ("BlockLight", Tag::ByteArray(vec![0x53; 2048])),
            ("SkyLight", Tag::ByteArray(vec![0xff; 2048])),
        ]);
        let root = NamedTag { name: "".into(), tag: Tag::compound([("Status", s("minecraft:full")), ("isLightOn", Tag::Byte(1)), ("sections", Tag::List(vec![section]))]) };
        let mut file = RegionFile::open_writable(dir.join("region/r.0.0.mca"), true).unwrap();
        file.write(ChunkPos::new(2, 3), &ChunkRecord::from_nbt(&root, Compression::Zlib, 1, Limits::saved()).unwrap()).unwrap();
        file.flush().unwrap();
        drop(file);
        let (h, columns) = build(&Options { world: dir.clone(), jar: dir.join("game.jar"), center: Some((40, 56)), radius: 1 }).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(columns.len(), 1);
        let c = columns[0].sections[8].as_ref().unwrap();
        let state = |y: usize| &h.states[c.blocks[index(3, y, 9)] as usize];
        assert!(state(0).is(OPAQUE) && state(0).boxes == [[0, 0, 0, 32, 32, 32]]);
        assert_eq!(state(1).boxes, [[0, 16, 0, 32, 32, 32]]);
        assert!(state(2).is(FLUID | TRANSLUCENT) && state(2).fluid_height == 28);
        assert_eq!(c.blocks[index(3, 3, 9)], 0);
        assert_eq!((c.light[0], c.light[1]), (0xf3, 0xf5));
        assert_eq!(columns[0].tints[5], [[0x10, 0x20, 0x30], columns[0].tints[5][1], [0x3f, 0x76, 0xe4]]);
        assert_eq!(h.spawn, [40.5, 66.0, 56.5]);
    }
}
