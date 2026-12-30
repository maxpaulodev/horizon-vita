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
use horizon_vita_core::blocks::{ITEM, Kind, kind, plain, split};
use horizon_vita_core::edit::light;
use horizon_vita_core::format::{self, *};
use horizon_vita_core::mesh::box_quads;
use horizon_world::region::RegionFile;
use horizon_world::registry::{BlockRegistry, BlockStateId};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

const MIN_SECTION: i32 = -4;
const SECTIONS: usize = 24;

pub type Properties = BTreeMap<String, String>;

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
pub fn text(t: Option<&Tag>) -> Option<String> {
    match t? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}
pub fn list(t: Option<&Tag>) -> &[Tag] {
    match t {
        Some(Tag::List(l)) => l,
        _ => &[],
    }
}
pub fn bare(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

/// A palette entry: a plain name, `id` and `properties`, or the capitalised names of older versions.
pub fn state_of(t: &Tag) -> (String, Properties) {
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

pub struct Blocks {
    pub jar: Zip,
    /// The greens baked into the sides of grass blocks: a second layer there would cost every hillside its speed.
    pub greens: Vec<[u8; 3]>,
    models: ModelLibrary,
    pub atlas: Atlas,
    pub states: Vec<State>,
    ids: HashMap<(String, Properties), u16>,
    groups: HashMap<String, u16>,
    definitions: HashMap<String, Option<BlockStateDefinition>>,
    pub unknown: Vec<String>,
    /// What the game has for mobs and a few blocks that no block model says (`entity-models.json` of a preparation).
    pub shapes: Option<serde_json::Value>,
}

/// What the game itself says of a state (`gameplay-facts.json` and the collision shapes of a preparation).
#[derive(Debug, Default, serde::Deserialize)]
pub struct Truth {
    emission: u8,
    dampening: u8,
    replaceable: bool,
    random_ticks: bool,
    item: Option<String>,
    #[serde(rename = "outline")]
    looked_at: Vec<[f64; 6]>,
    #[serde(skip)]
    outline: Vec<[i16; 6]>,
    #[serde(skip)]
    boxes: Vec<[i16; 6]>,
}
/// The truth of every state, in the registry's order.
pub fn truth(prepared: &Path, registry: &BlockRegistry) -> Result<Vec<Truth>, String> {
    #[derive(serde::Deserialize)]
    struct All {
        states: Vec<Truth>,
    }
    let bytes = std::fs::read(prepared.join("gameplay-facts.json")).map_err(|e| format!("gameplay-facts.json: {e}"))?;
    let mut all = serde_json::from_slice::<All>(&bytes).map_err(|e| format!("gameplay-facts.json: {e}"))?.states;
    let rules = horizon_world::level::Behaviours::load(registry, prepared).map_err(|e| e.to_string())?;
    let units = |b: [f64; 6]| b.map(|v| (v * UNITS as f64).round().clamp(-32.0, 64.0) as i16);
    for (i, t) in all.iter_mut().enumerate() {
        t.item = t.item.take().map(|n| bare(&n).to_string());
        t.outline = t.looked_at.drain(..).map(units).collect();
        // Shapes that hang on where the block is or on who asks: as they are when nobody does.
        t.boxes = match rules.collision_shape(BlockStateId(i as u32)) {
            Some(s) => s.boxes().iter().map(|b| (b.min_position(), b.max_position())).map(|(a, b)| units([a.x, a.y, a.z, b.x, b.y, b.z])).collect(),
            None => t.outline.clone(),
        };
        // One takes no steps higher than a block for a wall of many parts.
        if t.boxes.len() > 12 {
            t.boxes = vec![t.boxes.iter().skip(1).fold(t.boxes[0], |a: [i16; 6], b| std::array::from_fn(|i| if i < 3 { a[i].min(b[i]) } else { a[i].max(b[i]) }))];
        }
    }
    Ok(all)
}

const WATER: u16 = u16::MAX;
const LAVA: u16 = u16::MAX - 1;

impl Blocks {
    pub fn open(jar: &Path) -> Result<Self, String> {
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
            greens: vec![[145, 189, 89]],
            models: ModelLibrary::new(models).map_err(|e| e.to_string())?,
            atlas: Atlas::default(),
            states: vec![State { name: "air".into(), ..Default::default() }],
            ids: HashMap::new(),
            groups: HashMap::new(),
            definitions: HashMap::new(),
            unknown: Vec::new(),
            shapes: None,
        })
    }

    pub fn id(&mut self, key: (String, Properties)) -> Result<u16, String> {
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
            state.name = if properties.is_empty() { name } else { format!("{name}[{}]", properties.join(",")) }.into();
            self.states.push(state);
            u16::try_from(self.states.len() - 1).map_err(|_| "over 65535 block states")?
        };
        self.ids.insert(key, id);
        Ok(id)
    }

    /// Takes every state of the game, numbered as the game does, with what it says of each itself.
    pub fn all(&mut self, registry: &BlockRegistry, truth: &[Truth]) -> Result<(), String> {
        self.states.clear();
        for (i, t) in truth.iter().enumerate() {
            let name = horizon_vita_land::state_name(registry, i);
            let (block, properties) = split(&name);
            let properties: Properties = properties.split(',').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
            let mut s = if matches!(block, "air" | "cave_air" | "void_air" | "light" | "barrier" | "structure_void" | "moving_piston") { State::default() } else { self.state(block, &properties) };
            (s.opacity, s.glow, s.boxes) = (t.dampening, t.emission, t.boxes.clone().into());
            if t.outline != t.boxes {
                s.outline = t.outline.clone().into();
            }
            let usual = registry.default_state(&format!("minecraft:{block}")).is_some_and(|d| d.0 as usize == i);
            for (on, flag) in [(usual, USUAL), (t.replaceable, YIELDS), (t.item.as_deref() == Some(block), GIVEN), (t.random_ticks, LIVES)] {
                s.flags |= if on { flag } else { 0 };
            }
            s.name = name.into();
            self.states.push(s);
        }
        Ok(())
    }

    /// Adds what a player builds with and what water and lava need to run, whether or not the land holds any.
    pub fn more(&mut self) -> Result<(), String> {
        let mut known: HashSet<String> = self.states.iter().map(|s| plain(&s.name)).collect();
        let levels = ["water", "lava"].into_iter().flat_map(|f| (0..9).map(move |l| (f.to_string(), vec![("level", l.to_string())])));
        for (name, p) in building(&self.jar, &Order::read(&self.jar)).into_iter().chain(levels) {
            let p: Properties = p.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
            let list: Vec<String> = p.iter().map(|(k, v)| format!("{k}={v}")).collect();
            if known.insert(plain(&if list.is_empty() { name.clone() } else { format!("{name}[{}]", list.join(",")) })) {
                self.id((format!("minecraft:{name}"), p))?;
            }
        }
        Ok(())
    }

    /// Blocks whose item has a shape of its own: fences with two posts, whole beds.
    pub fn item_shapes(&mut self) -> Result<(), String> {
        let mut names: Vec<String> = self.states.iter().skip(1).map(|s| split(&s.name).0.to_string()).collect();
        let mut known = HashSet::new();
        names.retain(|n| known.insert(n.clone()));
        for name in names {
            let item: serde_json::Value = self.jar.read(&format!("assets/minecraft/items/{name}.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let model = &item["model"];
            // Moved, and some turned about: a quaternion of (0, 1, 0, 0).
            let one = |m: &serde_json::Value| {
                let t = &m["transformation"];
                m["model"].as_str().map(|n| (n.to_string(), std::array::from_fn(|i| t["translation"][i].as_f64().unwrap_or(0.0) as f32), t["left_rotation"][1].as_f64().is_some_and(|v| v.abs() > 0.9)))
            };
            let parts: Vec<(String, [f32; 3], bool)> = match model["type"].as_str() {
                Some("minecraft:composite") => model["models"].as_array().into_iter().flatten().filter_map(one).collect(),
                Some("minecraft:model") if model["model"].as_str().is_some_and(|m| m.ends_with("_inventory")) => one(model).into_iter().collect(),
                _ => continue,
            };
            let mut quads = Vec::new();
            for (id, at, about) in parts {
                let Ok(model) = self.models.resolve(&id) else { continue };
                let baked = bake_block_model(&model, BlockModelTransform::new(Default::default(), false)).map_err(|e| format!("model {id}: {e}"))?;
                quads.extend(baked.iter().map(|q| {
                    let mut q = self.quad(&name, &Properties::new(), q);
                    q.pos = q.pos.map(|p| std::array::from_fn(|i| (if about && i != 1 { -p[i] } else { p[i] }) + (at[i] * UNITS as f32) as i16));
                    q
                }));
            }
            if !quads.is_empty() {
                self.states.push(State { name: format!("{ITEM}{name}").into(), quads: lay(quads), ..Default::default() });
            }
        }
        Ok(())
    }

    fn texture(&mut self, sprite: &str, tint: Option<[u8; 3]>) -> u16 {
        if sprite.ends_with("block/grass_block_side") {
            let (jar, greens) = (&self.jar, &self.greens);
            let read = |n: &str| jar.read(&format!("assets/minecraft/textures/block/{n}.png")).ok().and_then(|b| first_frame(&b)).unwrap_or([[0; 4]; 256]);
            let atlas = &mut self.atlas;
            // One for each green, side by side.
            let all: Vec<u16> = greens.iter().map(|g| atlas.tile(&format!("{sprite}{g:?}"), || {
                let mut t = read("grass_block_side");
                for (p, o) in t.iter_mut().zip(read("grass_block_side_overlay")).filter(|(_, o)| o[3] > 127) {
                    (0..3).for_each(|i| p[i] = (o[i] as u32 * g[i] as u32 / 255) as u8);
                }
                t
            })).collect();
            return all[0];
        }
        let key = format!("{sprite}{tint:?}");
        let (jar, known) = (&self.jar, self.atlas.tiles.len());
        let tile = self.atlas.tile(&key, || {
            let (space, path) = sprite.split_once(':').unwrap_or(("minecraft", sprite));
            let bytes = jar.read(&format!("assets/{space}/textures/{path}.png")).unwrap_or_default();
            let mut t = first_frame(&bytes).unwrap_or_else(|| std::array::from_fn(|i| if (i % 16 / 8 + i / 128) % 2 == 0 { [248, 0, 248, 255] } else { [0, 0, 0, 255] }));
            if let Some(c) = tint {
                t.iter_mut().for_each(|p| (0..3).for_each(|i| p[i] = (p[i] as u32 * c[i] as u32 / 255) as u8));
            }
            // Those of bamboo are sprigs, not a block of foliage.
            if path.ends_with("leaves") && !path.contains("bamboo") { fast_leaves(t) } else { t }
        });
        if self.atlas.tiles.len() > known
            && let Some((mut frames, steps, blend)) = pictures(jar, sprite)
        {
            if let Some(c) = tint {
                frames.iter_mut().flatten().for_each(|p| (0..3).for_each(|i| p[i] = (p[i] as u32 * c[i] as u32 / 255) as u8));
            }
            self.atlas.stir(tile, &frames, steps, blend);
        }
        tile
    }

    fn state(&mut self, name: &str, properties: &Properties) -> State {
        let next = self.groups.len() as u16;
        let group = *self.groups.entry(name.into()).or_insert(next);
        let wet = matches!(name, "water" | "bubble_column" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass") || (properties.get("waterlogged").is_some_and(|v| v == "true"));
        let fluid = |b: &mut Self, sprite: &str, tint| {
            // The sides show it running down.
            let (t, side) = (b.texture(&format!("{sprite}_still"), None), b.texture(&format!("{sprite}_flow"), None));
            box_quads([0, 0, 0, 32, 32, 32], [t, t, side, side, side, side], [tint; 6])
        };
        if name == "lava" {
            let level = properties.get("level").and_then(|l| l.parse().ok()).unwrap_or(0);
            let mut quads = fluid(self, "minecraft:block/lava", 0);
            quads.iter_mut().for_each(|q| q.shade = 0);
            return State { flags: FLUID | CULL_SAME, group: LAVA, fluid_height: surface(level), quads: lay(quads), ..Default::default() };
        }
        let (mut quads, mut boxes) = self.model(name, properties);
        if name == "mangrove_roots" {
            // Sixteen faces to a block, in a swamp full of them, are more than the console bears: the outer six do.
            quads.retain(|q| q.cull < 6 && q.dir == q.cull);
        }
        if let Some(shapes) = self.shapes.take() {
            let (jar, atlas) = (&self.jar, &mut self.atlas);
            quads.extend(crate::coded::quads(&shapes, name, properties, &mut |skin, at, hue| {
                atlas.tile(&format!("{skin}{at:?}{hue:?}"), || crate::coded::cut(&jar.read(&format!("assets/minecraft/textures/entity/{skin}.png")).unwrap_or_default(), at, hue))
            }));
            self.shapes = Some(shapes);
        }
        if quads.is_empty() && name.contains("chest") {
            quads = self.chest(name, properties.get("facing").map_or("north", |f| f), properties.get("type").map_or("single", |t| t));
            boxes = vec![[2, 0, 2, 30, 28, 30]];
        }
        if quads.is_empty() && !matches!(name, "water" | "bubble_column") && !self.unknown.iter().any(|u| u == name) {
            self.unknown.push(name.into());
        }
        let full = (0..6u8).all(|d| quads.iter().any(|q| q.cull == d && q.dir == d && covers(q)));
        if passable(name) && !name.ends_with("campfire") && !full || quads.iter().all(|q| q.dir == 6) {
            boxes.clear();
        } else if let Some(own) = touched(name, properties) {
            boxes = own;
        }
        if wet {
            let level = if name == "water" { properties.get("level").and_then(|l| l.parse().ok()).unwrap_or(0) } else { 0 };
            let mut all = fluid(self, "minecraft:block/water", 3);
            all.append(&mut quads);
            let soaked = if matches!(name, "water" | "bubble_column") { 0 } else { SOAKED };
            return State { flags: FLUID | TRANSLUCENT | CULL_SAME | soaked, group: WATER, fluid_height: surface(level), quads: lay(all), boxes: boxes.into(), ..Default::default() };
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
        if matches!(name, "vine" | "glow_lichen" | "sculk_vein" | "resin_clump" | "leaf_litter" | "pink_petals" | "wildflowers" | "mangrove_propagule" | "pale_hanging_moss" | "cave_vines" | "cave_vines_plant") {
            flags |= SMALL;
        }
        State { flags, group, quads: lay(quads), boxes: boxes.into(), ..Default::default() }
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
        for (k, v) in [("axis", "y"), ("shape", "straight"), ("waterlogged", "false"), ("snowy", "false"), ("lit", "false"), ("stage", "0"), ("powered", "false"), ("in_wall", "false"), ("open", "false"), ("up", "false"), ("north", "false"), ("east", "false"), ("south", "false"), ("west", "false")] {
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

    /// Chests are drawn by code in the game, from a skin of their own: its box's net, upside down, cut to tiles here.
    fn chest(&mut self, name: &str, facing: &str, half: &str) -> Vec<Quad> {
        let skin = match name {
            "trapped_chest" => "trapped",
            "ender_chest" => "ender",
            _ if name.contains("copper") => ["exposed", "weathered", "oxidized"].iter().find(|w| name.contains(*w)).map_or("copper", |w| match *w {
                "exposed" => "copper_exposed",
                "weathered" => "copper_weathered",
                _ => "copper_oxidized",
            }),
            _ => "normal",
        };
        // Where a half begins and ends from left to right, in pixels; the two of a pair have a skin each.
        let (from, to, skin) = match half {
            "left" => (0, 15, format!("{skin}_left")),
            "right" => (1, 16, format!("{skin}_right")),
            _ => (1, 15, skin.to_string()),
        };
        let wide = to - from;
        let Some((w, _, px)) = self.jar.read(&format!("assets/minecraft/textures/entity/chest/{skin}.png")).ok().and_then(|b| picture(&b)).filter(|p| p.0 == 64 && p.1 == 64) else {
            let t = self.texture("minecraft:block/oak_planks", None);
            return box_quads([from as i16 * 2, 0, 2, to as i16 * 2, 28, 30], [t; 6], [0; 6]);
        };
        let at = |x: usize, y: usize| px[y * w + x];
        // The lid from 9 to 14 over the box from 0 to 10, as it is seen from outside.
        let side = |u: usize, from: usize, to: usize| -> Texture {
            std::array::from_fn(|i| {
                // A cube's net runs against the way one reads its sides.
                let (x, y) = (to - 1 - (i % 16).clamp(from, to - 1), (15 - i / 16).min(13));
                if y > 9 { at(u + x, 14 + y - 9) } else { at(u + x, 33 + y) }
            })
        };
        let flat = |u: usize, v: usize| -> Texture { std::array::from_fn(|i| at(u + (i % 16).clamp(from, to - 1) - from, v + 14 - (i / 16).clamp(1, 14))) };
        let lock: Texture = std::array::from_fn(|i| at(if wide == 14 { 4 + (i % 16 > 7) as usize } else { 3 }, 1 + (10usize.saturating_sub(15 - i / 16)).min(3)));
        let mut tile = |part: &str, t: Texture| self.atlas.tile(&format!("chest/{skin}/{part}"), || t);
        let (front, back, left, right) = (tile("front", side(28 + wide, from, to)), tile("back", side(14, 16 - to, 16 - from)), tile("left", side(0, 1, 15)), tile("right", side(14 + wide, 1, 15)));
        let (bottom, top, lock) = (tile("bottom", flat(14, 19)), tile("top", flat(14 + wide, 0)), tile("lock", lock));
        let mut quads = box_quads([from as i16 * 2, 0, 2, to as i16 * 2, 28, 30], [bottom, top, back, front, left, right], [0; 6]);
        let lock_at = match half {
            "left" => [0, 14, 30, 2, 22, 32],
            "right" => [30, 14, 30, 32, 22, 32],
            _ => [14, 14, 30, 18, 22, 32],
        };
        quads.extend(box_quads(lock_at, [lock; 6], [0; 6]));
        // Made looking south.
        let turns = ["south", "west", "north", "east"].iter().position(|f| *f == facing).unwrap_or(0);
        for _ in 0..turns {
            for q in &mut quads {
                q.pos = q.pos.map(|[x, y, z]| [32 - z, y, x]);
                let turned = |d: u8| [0, 1, 5, 4, 2, 3, 6][d as usize];
                (q.dir, q.cull) = (turned(q.dir), turned(q.cull));
            }
        }
        quads
    }

    fn quad(&mut self, name: &str, properties: &Properties, q: &ModelQuad) -> Quad {
        let direction = |d: Direction| Direction::ALL.iter().position(|&a| a == d).unwrap() as u8;
        let (tint, fixed) = if q.material.sprite.ends_with("block/grass_block_side") { (TURF, None) } else if q.tint_index < 0 { (0, None) } else { tint(name, properties) };
        let mut pos = q.positions.map(|p| p.map(|v| (v * UNITS as f32).round().clamp(-512.0, 512.0) as i16));
        // What lies a hair's breadth off a side, as lichen does, must not end up in it.
        for i in 0..3 {
            let at = q.positions[0][i] * UNITS as f32;
            let flat = q.positions.iter().all(|p| (p[i] * UNITS as f32 - at).abs() < 1e-3);
            for (side, off) in [(0.0, 1), (UNITS as f32, -1)] {
                let d = (at - side) * off as f32;
                if flat && d > 1e-3 && d < 0.5 {
                    pos.iter_mut().for_each(|p| p[i] += off);
                }
            }
        }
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
type State1 = (String, Vec<(&'static str, String)>);
/// Every block one can build with so far, in all the states it can take. Left out are those that do nothing without
/// rules this client does not have yet (redstone, signs, pots), and the game's inner ones.
pub fn building(jar: &Zip, order: &Order) -> Vec<State1> {
    const OUT: [&str; 45] = ["air", "infested_", "potted_", "wall_", "_banner", "shulker_box", "chest", "_head", "_skull", "fan", "test_", "structure_void", "command", "portal", "gateway", "kelp", "seagrass", "bubble_column", "lava", "water", "cauldron", "golem", "waxed_", "piston", "frogspawn", "vines", "spawner", "conduit", "pot", "heavy_core", "barrier", "lily_pad", "spore_blossom", "hanging_roots", "powder_snow", "bamboo_sapling", "petrified", "suspicious", "creaking", "end_rod", "candle", "sulfur_spike", "light", "jigsaw", "budding"];
    const SIDES: [&str; 4] = ["north", "east", "south", "west"];
    const NO: [&str; 2] = ["false", "true"];
    let mut names: Vec<String> = jar.names().filter_map(|n| n.strip_prefix("assets/minecraft/blockstates/")?.strip_suffix(".json").map(Into::into)).collect();
    names.retain(|n| {
        let barred = |n: &str| OUT.iter().any(|o| !matches!(*o, "light" | "air") && n.contains(o) || n == *o);
        let kept = matches!(n.as_str(), "potent_sulfur" | "chest" | "trapped_chest" | "reinforced_deepslate") || n.ends_with("wall_torch") && !n.contains("redstone") || kind(n) == Kind::Crop;
        kept || !barred(n)
    });
    names.sort_by_cached_key(|n| (order.of(n), n.clone()));
    // Every choice of each property.
    let all = |of: &[(&'static str, &[&str])]| -> Vec<Vec<(&'static str, String)>> {
        of.iter().fold(vec![vec![]], |made, (k, values)| made.iter().flat_map(|m| values.iter().map(|v| m.iter().cloned().chain([(*k, v.to_string())]).collect())).collect())
    };
    let ages = |n: usize| -> Vec<Vec<(&'static str, String)>> { (0..n).map(|a| vec![("age", a.to_string())]).collect() };
    let mut out = Vec::new();
    for name in names {
        let Some(json) = jar.read(&format!("assets/minecraft/blockstates/{name}.json")).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { continue };
        let mut keys: Vec<&str> = json["variants"].as_object().iter().flat_map(|v| v.keys()).flat_map(|k| k.split(',')).filter_map(|p| p.split_once('=')).map(|p| p.0).collect();
        keys.sort_unstable();
        keys.dedup();
        let states = match kind(&name) {
            Kind::Slab => all(&[("type", &["bottom", "top", "double"])]),
            Kind::Stairs => all(&[("facing", &SIDES), ("half", &["bottom", "top"]), ("shape", &["straight", "inner_left", "inner_right", "outer_left", "outer_right"])]),
            Kind::Fence(_) | Kind::Pane => all(&[("north", &NO), ("east", &NO), ("south", &NO), ("west", &NO)]),
            Kind::Wall => {
                let mut made = all(&[("up", &["true", "false"]), ("north", &["none", "low"]), ("east", &["none", "low"]), ("south", &["none", "low"]), ("west", &["none", "low"])]);
                // Without a post only a straight run.
                made.retain(|s| s[0].1 == "true" || s[1].1 == s[3].1 && s[2].1 == s[4].1 && s[1].1 != s[2].1);
                made
            }
            Kind::Gate => all(&[("facing", &SIDES), ("open", &NO)]),
            Kind::Door => all(&[("facing", &SIDES), ("half", &["lower", "upper"]), ("hinge", &["left", "right"]), ("open", &NO)]),
            Kind::Trapdoor => all(&[("facing", &SIDES), ("half", &["bottom", "top"]), ("open", &NO)]),
            Kind::Bed => all(&[("facing", &SIDES), ("part", &["head", "foot"])]),
            Kind::Tall => all(&[("half", &["lower", "upper"])]),
            Kind::WallTorch | Kind::Ladder | Kind::Cutter => all(&[("facing", &SIDES)]),
            Kind::Chest => all(&[("facing", &SIDES)]),
            Kind::Lantern => all(&[("hanging", &NO)]),
            Kind::Furnace(_) => all(&[("facing", &SIDES), ("lit", &NO)]),
            Kind::Crop => ages(if name == "beetroots" { 4 } else { 8 }),
            Kind::Stem => ages(8),
            Kind::Berry => ages(4),
            Kind::Farmland => all(&[("moisture", &["0", "7"])]),
            Kind::Cake => (0..7).map(|b| vec![("bites", b.to_string())]).collect(),
            Kind::Torch if name.contains("redstone") => continue,
            Kind::Fire => vec![vec![]],
            _ if name == "snow" => vec![vec![("layers", "1".into())]],
            _ => {
                let turns = name.ends_with("glazed_terracotta") || matches!(name.as_str(), "carved_pumpkin" | "jack_o_lantern" | "loom");
                match keys[..] {
                    [] | ["snowy"] if json["variants"].is_object() => vec![vec![]],
                    ["axis"] => all(&[("axis", &["y", "x", "z"])]),
                    ["facing"] if turns => all(&[("facing", &SIDES)]),
                    ["facing", "lit"] if name.ends_with("campfire") => all(&[("facing", &SIDES), ("lit", &["true"])]),
                    _ => continue,
                }
            }
        };
        out.extend(states.into_iter().map(|s| {
            // Straight stairs go without saying, as in the worlds this project makes.
            (name.clone(), s.into_iter().filter(|p| p.1 != "straight").collect())
        }));
    }
    out
}

/// What one bumps into, where that is not simply the model's boxes.
fn touched(name: &str, p: &Properties) -> Option<Vec<[i16; 6]>> {
    let is = |k: &str, v: &str| p.get(k).is_some_and(|x| x == v);
    let arms = |from: i16, to: i16, high: i16| -> Vec<[i16; 6]> {
        let there = |k: &str| p.get(k).is_some_and(|v| v != "false" && v != "none");
        let all = [("north", [from, 0, 0, to, high, from]), ("south", [from, 0, to, to, high, 32]), ("west", [0, 0, from, from, high, to]), ("east", [to, 0, from, 32, high, to])];
        all.iter().filter(|a| there(a.0)).map(|a| a.1).collect()
    };
    Some(match kind(name) {
        Kind::Fence(_) => [vec![[12, 0, 12, 20, 48, 20]], arms(12, 20, 48)].concat(),
        Kind::Pane => [vec![[14, 0, 14, 18, 32, 18]], arms(14, 18, 32)].concat(),
        Kind::Wall => [if is("up", "false") { vec![] } else { vec![[8, 0, 8, 24, 48, 24]] }, if is("up", "false") { arms(10, 22, 48).into_iter().map(|b| if b[0] == 10 && b[3] == 22 { [10, 0, b[2].min(16), 22, 48, b[5].max(16)] } else { [b[0].min(16), 0, 10, b[3].max(16), 48, 22] }).collect() } else { arms(10, 22, 48) }].concat(),
        Kind::Gate if is("open", "true") => vec![],
        Kind::Gate => vec![if is("facing", "east") || is("facing", "west") { [12, 0, 0, 20, 48, 32] } else { [0, 0, 12, 32, 48, 20] }],
        Kind::Ladder => vec![match p.get("facing").map(String::as_str) {
            Some("south") => [0, 0, 0, 32, 32, 6],
            Some("west") => [26, 0, 0, 32, 32, 32],
            Some("east") => [0, 0, 0, 6, 32, 32],
            _ => [0, 0, 26, 32, 32, 32],
        }],
        Kind::Bed => vec![[0, 0, 0, 32, 18, 32]],
        Kind::Cactus => vec![[2, 0, 2, 30, 30, 30]],
        Kind::Farmland => vec![[0, 0, 0, 32, 30, 32]],
        Kind::Crop | Kind::Stem | Kind::Berry | Kind::Fire => vec![],
        _ if name.ends_with("campfire") => vec![[0, 0, 0, 32, 14, 32]],
        _ => return None,
    })
}

/// Gives the states of a world made without the game its looks, names and order staying as they are, and adds
/// everything to build with.
pub fn dress(jar: &Path, states: &[State], turf: [u8; 3]) -> Result<(Vec<State>, Vec<u8>, u32), String> {
    let mut b = Blocks::open(jar)?;
    b.greens = vec![turf];
    for (i, s) in states.iter().enumerate().skip(1) {
        let (name, properties) = split(&s.name);
        let properties = properties.split(',').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        if b.id((format!("minecraft:{name}"), properties))? as usize != i {
            return Err(format!("{} twice", s.name));
        }
    }
    b.more()?;
    b.item_shapes()?;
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
/// `BlockColors.createDefault`: what the game colours, and with what.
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
        // `StemBlock`: from green to yellow as it ages.
        "melon_stem" | "pumpkin_stem" => {
            let age = properties.get("age").and_then(|p| p.parse::<u32>().ok()).unwrap_or(7);
            (0, Some([(age * 32) as u8, (255 - age * 8) as u8, (age * 4) as u8]))
        }
        "water_cauldron" => (3, None),
        "oak_leaves" | "jungle_leaves" | "acacia_leaves" | "dark_oak_leaves" | "mangrove_leaves" | "vine" => (2, None),
        // The dry leaves of a forest; other biomes' differ little.
        "leaf_litter" => (0, Some([163, 109, 70])),
        "grass_block" | "short_grass" | "tall_grass" | "fern" | "large_fern" | "potted_fern" | "bush" | "sugar_cane" | "pink_petals" | "wildflowers" => (1, None),
        // Others have a tint in their model that the game leaves white.
        _ => (0, None),
    }
}
/// The light a block gives.
fn glow(name: &str, properties: &Properties) -> u8 {
    match name {
        "lava" | "glowstone" | "sea_lantern" | "jack_o_lantern" | "shroomlight" | "fire" | "campfire" | "beacon" | "ochre_froglight" | "verdant_froglight" | "pearlescent_froglight" => 15,
        "torch" | "wall_torch" | "copper_torch" | "copper_wall_torch" | "end_rod" => 14,
        "furnace" | "smoker" | "blast_furnace" if properties.get("lit").is_some_and(|v| v == "true") => 13,
        "soul_torch" | "soul_wall_torch" | "soul_lantern" | "soul_fire" | "soul_campfire" | "crying_obsidian" => 10,
        n if n.ends_with("lantern") => 15,
        "enchanting_table" => 7,
        "sculk_catalyst" => 6,
        "brown_mushroom" => 1,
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
/// All pictures of a texture that moves, their order and how long each is seen, and whether they melt together.
type Pictures = (Vec<Texture>, Vec<(u16, u16)>, bool);
fn pictures(jar: &Zip, sprite: &str) -> Option<Pictures> {
    let (space, path) = sprite.split_once(':').unwrap_or(("minecraft", sprite));
    let read = |end: &str| jar.read(&format!("assets/{space}/textures/{path}.png{end}")).ok();
    let how: serde_json::Value = serde_json::from_slice(&read(".mcmeta")?).ok()?;
    let how = how.get("animation")?;
    let (w, h, px) = picture(&read("")?)?;
    let frames: Vec<Texture> = (0..h / w).map(|f| cut(w, &px[f * w * w..][..w * w])).collect();
    let usual = how["frametime"].as_u64().unwrap_or(1) as u16;
    let steps = match how["frames"].as_array() {
        Some(all) => all.iter().filter_map(|s| Some((s.as_u64().or_else(|| s["index"].as_u64())? as u16, s["time"].as_u64().map_or(usual, |t| t as u16)))).filter(|s| (s.0 as usize) < frames.len()).collect(),
        None => (0..frames.len() as u16).map(|i| (i, usual)).collect(),
    };
    Some((frames, steps, how["interpolate"].as_bool().unwrap_or(false)))
}
/// Sixteen pixels a side of a square picture: of those of running liquids, which are twice as large, a quarter.
fn cut(side: usize, px: &[[u8; 4]]) -> Texture {
    std::array::from_fn(|i| px[i / 16 * side + i % 16])
}
fn first_frame(bytes: &[u8]) -> Option<Texture> {
    let (w, h, px) = picture(bytes)?;
    if w == 32 && h > w {
        return Some(cut(w, &px));
    }
    let side = w.min(h);
    Some(std::array::from_fn(|i| px[i / 16 * side / 16 * w + i % 16 * side / 16]))
}

pub struct Biomes {
    grass: Option<(usize, usize, Vec<[u8; 4]>)>,
    foliage: Option<(usize, usize, Vec<[u8; 4]>)>,
    known: HashMap<String, Tint>,
}
impl Biomes {
    pub fn open(jar: &Zip) -> Self {
        let map = |n: &str| jar.read(&format!("assets/minecraft/textures/colormap/{n}.png")).ok().and_then(|b| picture(&b));
        Self { grass: map("grass"), foliage: map("foliage"), known: HashMap::new() }
    }
    /// The grass of all biomes, that of the plains first.
    pub fn greens(&mut self, jar: &Zip) -> Vec<[u8; 3]> {
        let names = jar.names().filter_map(|n| n.strip_prefix("data/minecraft/worldgen/biome/")?.strip_suffix(".json"));
        let mut all = vec![self.tint(jar, "plains")[0]];
        for n in names {
            let g = self.tint(jar, n)[0];
            // Those that nobody can tell apart share one.
            if all.iter().all(|a| (0..3).map(|i| a[i].abs_diff(g[i])).max() > Some(6)) {
                all.push(g);
            }
        }
        all
    }
    pub fn tint(&mut self, jar: &Zip, name: &str) -> Tint {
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
    let mut biomes = Biomes::open(&blocks.jar);
    blocks.greens = biomes.greens(&blocks.jar);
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
    blocks.more()?;
    blocks.item_shapes()?;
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
        greens: blocks.greens,
        moves: std::mem::take(&mut blocks.atlas.moving),
        ..Default::default()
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
    let mut c = Column { x, z, sections: vec![None; SECTIONS], tints: [[[124, 189, 107], [72, 181, 24], [63, 118, 228]]; 16], ..Default::default() };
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
    for b in list(root.get("block_entities")) {
        let at = [b.get("x"), b.get("y"), b.get("z")].map(|v| number(v).map(|v| v as i32));
        if let (Tag::Compound(chest), [Some(x), Some(y), Some(z)]) = (b, at)
            && let Some(table) = horizon_vita_land::table(chest)
        {
            c.loot.push(([x, y, z], table));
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
    // The biome of a block, counted from the column's own corner.
    let named = |x: usize, y: usize, z: usize| -> Option<&str> {
        let (names, cells) = found[y / S].as_ref()?;
        let cell = if cells.len() == 64 { (y % S / 4 * 4 + z / 4) * 4 + x / 4 } else { index(x, y % S, z) };
        Some(names.get(cells[cell])?)
    };
    let number = |x, y, z| named(x, y, z).map_or(format::NOWHERE, |n| format::biome(bare(n)));
    let mut of = format::Biomes { top: [format::NOWHERE; 16], deep: (0..SECTIONS).map(|s| std::array::from_fn(|i| number((i & 1) * 8 + 4, s * S + (i >> 2) * 8 + 4, (i >> 1 & 1) * 8 + 4))).collect() };
    for (i, t) in c.tints.iter_mut().enumerate() {
        let (bx, bz) = (i % 4 * 4 + 2, i / 4 * 4 + 2);
        // The biome at the surface.
        let top = (0..SECTIONS * S).rev().find(|&y| c.sections[y / S].as_ref().is_some_and(|s| s.blocks[index(bx, y % S, bz)] != 0)).unwrap_or(0);
        of.top[i] = number(bx, top, bz);
        if let Some(name) = named(bx, top, bz) {
            *t = biomes.tint(&blocks.jar, name);
        }
    }
    c.biomes = Some(of);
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
        assert!(state(0).is(OPAQUE) && *state(0).boxes == [[0, 0, 0, 32, 32, 32]]);
        assert_eq!(state(1).boxes[..], [[0, 16, 0, 32, 32, 32]]);
        assert!(state(2).is(FLUID | TRANSLUCENT) && state(2).fluid_height == 28);
        assert_eq!(c.blocks[index(3, 3, 9)], 0);
        assert_eq!((c.light[0], c.light[1]), (0xf3, 0xf5));
        assert_eq!(columns[0].tints[5], [[0x10, 0x20, 0x30], columns[0].tints[5][1], [0x3f, 0x76, 0xe4]]);
        assert_eq!(h.spawn, [40.5, 66.0, 56.5]);
    }
}
