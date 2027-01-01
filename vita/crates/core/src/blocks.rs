//! What the game knows of each block beyond its looks: hardness, tools, drops, sounds and how it behaves.
//! Worked out from the names in the world file, so an imported world plays by the same rules as the demo.
use crate::format::{FLUID, GIVEN, LIVES, OPAQUE, SOAKED, State, USUAL, YIELDS};
use crate::player::Feel;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    None,
    Pickaxe,
    Axe,
    Shovel,
    Sword,
    Shears,
    Hoe,
}
impl Tool {
    pub const ALL: [Tool; 7] = [Self::None, Self::Pickaxe, Self::Axe, Self::Shovel, Self::Sword, Self::Shears, Self::Hoe];
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Material {
    #[default]
    Stone,
    Wood,
    Dirt,
    Sand,
    Plant,
    Glass,
    Cloth,
}
/// How a block behaves when it is put down, used and left alone, by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Plain,
    Slab,
    Stairs,
    /// Of wood or not: those do not join.
    Fence(bool),
    Gate,
    Pane,
    Wall,
    Door,
    Trapdoor,
    Bed,
    /// A plant two blocks high.
    Tall,
    Torch,
    WallTorch,
    Ladder,
    Lantern,
    /// Stands on soil.
    Plant,
    Sapling,
    Crop,
    Stem,
    Berry,
    Farmland,
    Cane,
    Cactus,
    Leaves,
    Carpet,
    Table,
    /// The place in `Recipes::cook`.
    Furnace(u8),
    Cutter,
    Chest,
    Cake,
    Tnt,
    Fire,
}
pub fn kind(n: &str) -> Kind {
    let ends = |e: &[&str]| e.iter().any(|e| n.ends_with(e));
    match n {
        "crafting_table" => Kind::Table,
        "furnace" => Kind::Furnace(0),
        "blast_furnace" => Kind::Furnace(1),
        "smoker" => Kind::Furnace(2),
        "stonecutter" => Kind::Cutter,
        "chest" | "trapped_chest" | "barrel" => Kind::Chest,
        n if n.ends_with("copper_chest") => Kind::Chest,
        "cake" => Kind::Cake,
        "tnt" => Kind::Tnt,
        "fire" | "soul_fire" => Kind::Fire,
        "ladder" => Kind::Ladder,
        "farmland" => Kind::Farmland,
        "wheat" | "carrots" | "potatoes" | "beetroots" => Kind::Crop,
        "melon_stem" | "pumpkin_stem" => Kind::Stem,
        "sweet_berry_bush" => Kind::Berry,
        "sugar_cane" => Kind::Cane,
        "cactus" => Kind::Cactus,
        "tall_grass" | "large_fern" | "sunflower" | "lilac" | "rose_bush" | "peony" => Kind::Tall,
        "short_grass" | "fern" | "dandelion" | "golden_dandelion" | "torchflower" | "poppy" | "blue_orchid" | "allium" | "azure_bluet" | "oxeye_daisy" | "cornflower" | "wither_rose" | "lily_of_the_valley" | "bush" | "firefly_bush" | "red_shrub" | "open_eyeblossom" | "closed_eyeblossom" | "dead_bush" | "short_dry_grass" | "tall_dry_grass" => Kind::Plant,
        _ if n.ends_with("wall_torch") => Kind::WallTorch,
        _ if n.ends_with("torch") => Kind::Torch,
        _ if ends(&["_sapling", "azalea"]) && !n.starts_with("potted") => Kind::Sapling,
        _ if ends(&["_tulip"]) && !n.starts_with("potted") => Kind::Plant,
        _ if ends(&["lantern"]) && !ends(&["sea_lantern", "o_lantern"]) => Kind::Lantern,
        _ if ends(&["_slab"]) => Kind::Slab,
        _ if ends(&["_stairs"]) => Kind::Stairs,
        _ if ends(&["_fence"]) => Kind::Fence(n != "nether_brick_fence"),
        _ if ends(&["_fence_gate"]) => Kind::Gate,
        _ if ends(&["glass_pane", "_bars"]) => Kind::Pane,
        _ if ends(&["_wall"]) => Kind::Wall,
        _ if ends(&["_door"]) => Kind::Door,
        _ if ends(&["_trapdoor"]) => Kind::Trapdoor,
        _ if ends(&["_bed"]) => Kind::Bed,
        _ if ends(&["_leaves"]) => Kind::Leaves,
        _ if ends(&["_carpet"]) => Kind::Carpet,
        _ => Kind::Plain,
    }
}

/// What a mob makes of a block on its way: `WalkNodeEvaluator.getPathTypeFromState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Way {
    #[default]
    Open,
    Blocked,
    Water,
    Lava,
    Fence,
    /// A trapdoor, a lily pad or a big dripleaf.
    Trap,
    /// Loose snow.
    Snow,
    Rail,
    /// Fire, magma, a campfire.
    Burning,
    /// A cactus, a berry bush.
    Harm,
    /// An open door, and one of wood that is shut.
    Doorway,
    Door,
    Leaves,
    Sticky,
    /// Wither roses and pointed stones.
    Careful,
}
impl Way {
    fn of(i: &Info, name: &str, properties: &str, tall: bool, boxes: &[[f32; 6]]) -> Self {
        let open = properties.contains("open=true");
        match i.block {
            "powder_snow" => Way::Snow,
            "lily_pad" | "big_dripleaf" => Way::Trap,
            "cactus" | "sweet_berry_bush" => Way::Harm,
            "honey_block" => Way::Sticky,
            "wither_rose" | "pointed_dripstone" | "sulfur_spike" => Way::Careful,
            n if n.ends_with("_trapdoor") => Way::Trap,
            n if n.ends_with("rail") => Way::Rail,
            n if n.ends_with("_leaves") => Way::Leaves,
            _ if i.lava && i.fluid => Way::Lava,
            "fire" | "soul_fire" | "magma_block" | "lava_cauldron" => Way::Burning,
            "campfire" | "soul_campfire" if properties.contains("lit=true") => Way::Burning,
            n if i.kind == Kind::Door => if open { Way::Doorway } else if n == "iron_door" { Way::Blocked } else { Way::Door },
            _ if matches!(i.kind, Kind::Fence(_) | Kind::Wall) || i.kind == Kind::Gate && !open || tall => Way::Fence,
            _ if i.kind == Kind::Carpet || matches!(name, "snow[layers=1]" | "snow[layers=2]" | "snow[layers=3]" | "snow[layers=4]") || boxes.is_empty() || i.kind == Kind::Gate => if i.fluid { Way::Water } else { Way::Open },
            _ => Way::Blocked,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Info {
    /// The name without its properties.
    pub block: &'static str,
    pub hardness: f32,
    /// How well it stands an explosion, where the game's own facts say so.
    pub resists: Option<f32>,
    pub tool: Tool,
    /// Drops nothing, and mines slowly, without its tool.
    pub needs_tool: bool,
    /// How good the tool must be, as `items::Item::tier`.
    pub tier: u8,
    pub kind: Kind,
    /// Its place in the pack's list of facts.
    pub fact: Option<u16>,
    /// Grows, spreads or withers by itself.
    pub lives: bool,
    /// One can climb it.
    pub climbs: bool,
    pub material: Material,
    pub opaque: bool,
    pub opacity: u8,
    pub glow: u8,
    pub feel: Feel,
    /// Collision boxes in blocks.
    pub boxes: Arc<[[f32; 6]]>,
    /// The boxes that are aimed at, and what holds all of them.
    pub reach: Arc<[[f32; 6]]>,
    pub outline: [f32; 6],
    pub fluid: bool,
    pub lava: bool,
    /// Something that stands in water: a plant, or a block with water in it.
    pub wet: bool,
    /// A liquid's amount, 8 for a source, and whether it falls.
    pub amount: u8,
    pub falling: bool,
    /// Something can be put in its place.
    pub gives_way: bool,
    /// Breaks when the block under it goes.
    pub rests: bool,
    /// Falls as sand does.
    pub drops_down: bool,
    pub way: Way,
    /// What mining it gives; 0 = nothing.
    pub loot: u16,
    /// What villagers have a use for.
    pub site: Option<crate::mobs::goals::Site>,
}

/// A block's states, and the one it has unless something else is said.
#[derive(Default)]
struct Kin {
    states: Vec<u16>,
    usual: u16,
}

pub struct Blocks {
    pub info: Vec<Info>,
    pub names: Vec<Arc<str>>,
    kin: HashMap<&'static str, Kin>,
    /// The numbers turtle eggs have, for whoever is after them.
    pub eggs: std::ops::RangeInclusive<u16>,
    by_block: HashMap<&'static str, u16>,
    /// The state each block is given out as, in the order of the world file.
    pub items: Vec<u16>,
    /// `Info::lives` of each state, close together: asked for hundreds of blocks a tick.
    pub lives: Vec<bool>,
    /// The state each is shown as when it is an item: some have a shape for that alone.
    shows: HashMap<u16, u16>,
    /// Water by amount: `[0]` falling, 1..=7 flowing, 8 the source. 0 where the world file lacks them.
    pub water: [u16; 9],
    pub lava: [u16; 9],
    pub dirt: u16,
    pub grass: u16,
    /// Whether the file has every state of the game, numbered as the game does.
    pub whole: bool,
}

fn hardness(n: &str) -> (f32, Tool, bool, Material) {
    use Material as M;
    use Tool::*;
    let has = |p: &[&str]| p.iter().any(|p| n.contains(p));
    if n == "bedrock" || has(&["portal", "command_block", "barrier"]) {
        return (-1.0, None, false, M::Stone);
    }
    if has(&["obsidian"]) {
        return (50.0, Pickaxe, true, M::Stone);
    }
    if has(&["leaves"]) {
        return (0.2, Shears, false, M::Plant);
    }
    if has(&["glass", "lantern", "glowstone", "ice", "sea_lantern"]) {
        return (0.3, None, false, M::Glass);
    }
    if has(&["moss", "sponge", "hay_block", "wart_block", "shroomlight", "azalea", "dried_kelp"]) && !has(&["mossy", "stone"]) {
        return (0.5, None, false, M::Plant);
    }
    if has(&["wool", "carpet", "bed"]) && !has(&["bedrock"]) {
        return (0.8, Shears, false, M::Cloth);
    }
    if n == "snow_block" || n == "snow" || n == "powder_snow" {
        return (0.2, Shovel, false, M::Cloth);
    }
    if n == "grass_block" || n == "mycelium" || n == "podzol" {
        return (0.6, Shovel, false, M::Plant);
    }
    if has(&["dirt", "mud", "farmland", "clay", "soul_soil"]) && !has(&["brick", "terracotta"]) {
        return (0.5, Shovel, false, M::Dirt);
    }
    if (has(&["sand", "gravel", "concrete_powder"])) && !has(&["sandstone"]) {
        return (0.5, Shovel, false, M::Sand);
    }
    if has(&["planks", "log", "wood", "stem", "hyphae", "bookshelf", "chest", "crafting", "barrel", "sign", "door", "loom", "ladder", "pumpkin", "melon", "_table", "jukebox", "note_block", "beehive", "bee_nest", "composter", "mosaic", "bamboo_block", "mangrove_roots"]) || ["oak_", "spruce_", "birch_", "jungle_", "acacia_", "cherry_", "mangrove_", "bamboo_", "poplar_", "crimson_", "warped_"].iter().any(|w| n.contains(w) && has(&["slab", "stairs", "fence"])) {
        return (2.0, Axe, false, M::Wood);
    }
    if has(&["deepslate"]) {
        return (if has(&["ore"]) { 4.5 } else { 3.0 }, Pickaxe, true, M::Stone);
    }
    if has(&["ore"]) || n.starts_with("iron_") || n.starts_with("gold_") || n.starts_with("diamond_") || n.starts_with("coal_") {
        return (3.0, Pickaxe, true, M::Stone);
    }
    if has(&["cobble", "brick"]) {
        return (2.0, Pickaxe, true, M::Stone);
    }
    if has(&["netherrack"]) {
        return (0.4, Pickaxe, true, M::Stone);
    }
    if has(&["sandstone"]) {
        return (0.8, Pickaxe, true, M::Stone);
    }
    (1.5, Pickaxe, true, M::Stone)
}

/// Before the name of a block: its shape as an item, no block of the world.
pub const ITEM: &str = "item:";
/// Small things without rules of their own that lie on the ground.
const FLOOR: [&str; 13] = ["rail", "mushroom", "petals", "wildflowers", "leaf_litter", "roots", "sprouts", "redstone_wire", "pressure_plate", "repeater", "comparator", "nether_wart", "flower"];

fn loot(n: &str) -> Option<&str> {
    Some(match n {
        "grass_block" | "dirt_path" | "farmland" | "mycelium" | "podzol" => "dirt",
        "stone" => "cobblestone",
        "deepslate" => "cobbled_deepslate",
        _ if n.contains("leaves") || n.contains("glass") || n.contains("ice") || matches!(n, "short_grass" | "tall_grass" | "fern" | "snow" | "vine" | "cobweb") => return None,
        _ => n,
    })
}

/// A name without the properties that are as they usually are: worlds of the game write them all, others none.
pub fn plain(name: &str) -> String {
    let (block, properties) = split(name);
    let usual = |p: &&str| !matches!(*p, "shape=straight" | "waterlogged=false" | "powered=false" | "snowy=false" | "occupied=false" | "in_wall=false" | "unstable=false" | "stage=0" | "type=single" | "lit=false") && !p.starts_with("distance=") && !p.starts_with("persistent=");
    let kept: Vec<&str> = properties.split(',').filter(|p| !p.is_empty()).filter(usual).collect();
    if kept.is_empty() { block.into() } else { format!("{block}[{}]", kept.join(",")) }
}
/// `name[a=b,c=d]` as the name and what is between the brackets.
pub fn split(name: &str) -> (&str, &str) {
    name.strip_suffix(']').and_then(|n| n.split_once('[')).unwrap_or((name, ""))
}

/// What a property is where a name does not have it.
fn common(key: &str) -> Option<&'static str> {
    Some(match key {
        "shape" => "straight",
        "waterlogged" | "powered" | "snowy" | "occupied" | "in_wall" | "unstable" | "lit" | "persistent" | "extended" | "triggered" => "false",
        "stage" => "0",
        "type" => "single",
        _ => return None,
    })
}
fn pairs(properties: &str) -> impl Iterator<Item = (&str, &str)> {
    properties.split(',').filter_map(|p| p.split_once('='))
}
fn among<'a>(properties: &'a str, key: &str) -> Option<&'a str> {
    pairs(properties).find(|p| p.0 == key).map(|p| p.1)
}

impl Blocks {
    pub fn new(states: &[State]) -> Self {
        let facts: HashMap<&str, usize> = crate::pack::pack().map(|p| p.facts.iter().enumerate().map(|(i, f)| (f.name.as_str(), i)).collect()).unwrap_or_default();
        let whole = states.iter().any(|s| s.flags & USUAL != 0);
        // Block names live as long as the program: there are few, and everything asks for them.
        let mut kin: HashMap<&'static str, Kin> = HashMap::new();
        // Lists of boxes are shared as in the file.
        let mut shapes: HashMap<*const [i16; 6], Arc<[[f32; 6]]>> = HashMap::new();
        let mut boxes = |l: &Arc<[[i16; 6]]>| -> Arc<[[f32; 6]]> {
            if l.is_empty() {
                return NONE.with(Arc::clone);
            }
            shapes.entry(l.as_ptr()).or_insert_with(|| l.iter().map(|b| b.map(|v| v as f32 / 32.0)).collect()).clone()
        };
        let mut info: Vec<Info> = Vec::with_capacity(states.len());
        for (i, s) in states.iter().enumerate() {
            let block = split(&s.name).0;
            let k = match kin.get_mut(block) {
                Some(k) => k,
                None => kin.entry(Box::leak(block.to_string().into_boxed_str())).or_default(),
            };
            if k.states.is_empty() || s.flags & USUAL != 0 {
                k.usual = i as u16;
            }
            // What is the same for all states of a block is worked out for its first.
            let first = k.states.first().map(|&f| &info[f as usize]);
            let new = match first {
                Some(f) => f.clone(),
                None => Info::block(kin.get_key_value(block).map_or("", |k| k.0), s, &facts),
            };
            kin.get_mut(block).expect("just put there").states.push(i as u16);
            // Powder snow has a shape only for who falls on it or wears the boots for it: `player::Trodden`.
            let own = if block == "powder_snow" { NONE.with(Arc::clone) } else { boxes(&s.boxes) };
            info.push(new.state(s, whole, own, boxes(if s.outline.is_empty() { &s.boxes } else { &s.outline })));
        }
        info[0] = Info { gives_way: true, hardness: -1.0, ..Default::default() };
        // One state of each block is the item: the most ordinary one there is.
        let mut best: HashMap<&'static str, (i32, u16)> = HashMap::new();
        for (i, s) in states.iter().enumerate().skip(1) {
            let (block, properties) = split(&s.name);
            if block.starts_with(ITEM) || block.is_empty() {
                continue;
            }
            if whole {
                if s.flags & (USUAL | GIVEN) == USUAL | GIVEN {
                    best.insert(info[i].block, (0, i as u16));
                }
                continue;
            }
            let half = ["piston_head", "_head", "_skull", "_banner"].iter().any(|e| block.ends_with(e)) || (block.contains("wall_") && !block.ends_with("_wall")) || matches!(info[i].kind, Kind::Crop | Kind::Stem | Kind::Berry | Kind::Fire) || matches!(block, "tall_seagrass" | "kelp_plant" | "piston_head");
            if info[i].fluid || half || s.quads.is_empty() {
                continue;
            }
            let score = ["axis=y", "type=bottom", "facing=north", "half=bottom", "shape=straight", "waterlogged=false", "distance=7", "snowy=false", "lit=true", "half=lower", "hinge=left", "open=false", "part=head", "age=0", "north=false", "east=false", "south=false", "west=false", "up=true", "north=none", "east=none", "south=none", "west=none", "hanging=false", "layers=1", "bites=0", "moisture=0"].iter().filter(|p| properties.contains(*p)).count() as i32;
            let e = best.entry(info[i].block).or_insert((score, i as u16));
            if score > e.0 {
                *e = (score, i as u16);
            }
        }
        let mut items: Vec<u16> = best.values().map(|b| b.1).collect();
        items.sort_unstable();
        for i in &mut info {
            i.loot = loot(i.block).and_then(|l| best.get(l).or_else(|| best.get(i.block))).map_or(0, |b| b.1);
        }
        let shows = states.iter().enumerate().filter_map(|(i, s)| Some((best.get(split(&s.name).0.strip_prefix(ITEM)?)?.1, i as u16))).collect();
        let lives = info.iter().map(|i| i.lives).collect();
        let named = |n: &str| best.get(n).map_or(0, |b| b.1);
        let (dirt, grass) = (named("dirt"), named("grass_block"));
        let by_block = best.iter().map(|b| (*b.0, b.1.1)).collect();
        crate::items::acquaint(&info);
        let egg = |i: &Info| i.block == "turtle_egg";
        let eggs = info.iter().position(egg).unwrap_or(1) as u16..=info.iter().rposition(egg).unwrap_or(0) as u16;
        let mut all = Self { shows, lives, eggs, info, names: states.iter().map(|s| s.name.clone()).collect(), kin, by_block, items, water: [0; 9], lava: [0; 9], dirt, grass, whole };
        for lava in [false, true] {
            let name = if lava { "lava" } else { "water" };
            let of = std::array::from_fn(|i| all.exactly(&format!("{name}[level={}]", if i == 0 { 8 } else { 8 - i })).unwrap_or(0));
            if lava { all.lava = of } else { all.water = of }
        }
        all
    }
    pub fn get(&self, id: u16) -> &Info {
        &self.info[id as usize]
    }
    /// The state with this name, properties and all; the bare name of a block is its item.
    pub fn state(&self, name: &str) -> Option<u16> {
        if !name.contains('[') && let Some(i) = self.item(name) {
            return Some(i);
        }
        self.exactly(name).or_else(|| self.item(name))
    }
    /// The very state, properties that are not named being as they usually are; none where the world file lacks it.
    pub fn exactly(&self, name: &str) -> Option<u16> {
        let (block, properties) = split(name);
        self.find(block, &mut pairs(properties))
    }
    fn find(&self, block: &str, wanted: &mut dyn Iterator<Item = (&str, &str)>) -> Option<u16> {
        let kin = self.kin.get(block)?;
        let usual = split(&self.names[kin.usual as usize]).1;
        let wanted: Vec<(&str, &str)> = wanted.collect();
        kin.states.iter().copied().find(|&i| {
            let has = split(&self.names[i as usize]).1;
            let named = |k: &str| wanted.iter().find(|w| w.0 == k).map(|w| w.1);
            wanted.iter().all(|(k, v)| among(has, k).or_else(|| common(k)).is_none_or(|h| h == *v))
                && pairs(has).all(|(k, v)| named(k).is_some() || common(k).filter(|_| !self.whole).or_else(|| among(usual, k)) == Some(v))
        })
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(|n| &**n)
    }
    /// The item state of a block called `block`.
    pub fn item(&self, block: &str) -> Option<u16> {
        self.by_block.get(block).copied()
    }
    /// A property of a state.
    pub fn property(&self, id: u16, key: &str) -> Option<&str> {
        among(split(&self.names[id as usize]).1, key)
    }
    /// The same block with other properties, where the world file has it.
    pub fn alter(&self, id: u16, changes: &[(&str, &str)]) -> Option<u16> {
        let (block, properties) = split(&self.names[id as usize]);
        let kept = pairs(properties).filter(|p| changes.iter().all(|c| c.0 != p.0));
        self.find(block, &mut kept.chain(changes.iter().copied())).or_else(|| self.item(block))
    }
    /// The state of another block that has all the same properties.
    pub fn like(&self, id: u16, block: &str) -> Option<u16> {
        self.find(block, &mut pairs(split(&self.names[id as usize]).1))
    }
    /// The state a block is shown as in the hand, on the ground and on the screen.
    pub fn shown(&self, item: u16) -> u16 {
        self.shows.get(&item).copied().unwrap_or(item)
    }
    /// What breaking a state gives, by the game's own table; `None` where there is none.
    pub fn loot(&self, id: u16, tool: crate::items::Stack, blast: Option<f32>, r: &mut crate::random::Random) -> Option<Vec<crate::loot::Found>> {
        let fact = &crate::pack::pack()?.facts[self.get(id).fact? as usize];
        Some(crate::loot::roll(&fact.loot, &crate::loot::Case { tool, blast, is: &|k| self.property(id, k), ..Default::default() }, r))
    }
}

thread_local! {
    /// No boxes at all, which most states have.
    static NONE: Arc<[[f32; 6]]> = Arc::from([]);
}
/// What holds all boxes, kept within the block.
fn around(points: impl Iterator<Item = [f32; 3]>) -> [f32; 6] {
    let mut out = [1.0f32, 1.0, 1.0, 0.0, 0.0, 0.0];
    for p in points {
        (0..3).for_each(|i| {
            out[i] = out[i].min(p[i].clamp(0.0, 1.0));
            out[i + 3] = out[i + 3].max(p[i].clamp(0.0, 1.0));
        });
    }
    out
}

impl Info {
    /// What all states of a block have in common.
    fn block(block: &'static str, s: &State, facts: &HashMap<&str, usize>) -> Self {
        let fluid = s.flags & FLUID != 0;
        let plant = s.boxes.is_empty() && !fluid;
        let kind = kind(block);
        let (mut hard, tool, needs_tool, mut material) = hardness(block);
        if plant {
            (hard, material) = (0.0, if block.contains("torch") || block.contains("rail") { Material::Wood } else { Material::Plant });
        }
        // The game's own numbers, where its pack is there.
        let fact = crate::pack::pack().and_then(|p| Some((p, *facts.get(block)?)));
        let (mut tier, mut tool, mut needs_tool) = (0, if plant { Tool::None } else { tool }, needs_tool && !plant);
        if let Some((p, i)) = fact {
            let f = &p.facts[i];
            (hard, needs_tool, tier) = (f.hardness, f.needs_tool, f.tier);
            tool = Tool::ALL.get(f.tool as usize).copied().unwrap_or_default();
        }
        Self {
            block,
            hardness: hard,
            resists: fact.map(|f| f.0.facts[f.1].resists),
            tool,
            needs_tool,
            tier,
            kind,
            fact: fact.map(|f| f.1 as u16),
            climbs: matches!(block, "ladder" | "vine" | "twisting_vines" | "weeping_vines" | "twisting_vines_plant" | "weeping_vines_plant" | "cave_vines" | "cave_vines_plant" | "scaffolding"),
            material,
            feel: feel(block),
            lava: block == "lava",
            rests: plant && (kind != Kind::Plain || FLOOR.iter().any(|f| block.contains(f)) && !block.contains("wall")) || matches!(block, "snow" | "vine") || matches!(kind, Kind::Door | Kind::Bed | Kind::Ladder | Kind::Lantern | Kind::Carpet | Kind::Cactus | Kind::Farmland | Kind::Cake),
            drops_down: matches!(block, "sand" | "red_sand" | "gravel") || block.ends_with("concrete_powder"),
            ..Default::default()
        }
    }
    /// And what this one has besides.
    fn state(self, s: &State, whole: bool, boxes: Arc<[[f32; 6]]>, reach: Arc<[[f32; 6]]>) -> Self {
        let (block, properties) = split(&s.name);
        let (fluid, wet) = (s.flags & FLUID != 0, s.flags & SOAKED != 0);
        let reach = if reach.is_empty() { boxes.clone() } else { reach };
        let outline = if !reach.is_empty() {
            around(reach.iter().flat_map(|b| [[b[0], b[1], b[2]], [b[3], b[4], b[5]]]))
        } else {
            around(s.quads[if wet { 6.min(s.quads.len()) } else { 0 }..].iter().flat_map(|q| q.pos).map(|p| p.map(|v| v as f32 / 32.0)))
        };
        let level: u8 = among(properties, "level").and_then(|l| l.parse().ok()).unwrap_or(0);
        let level = if matches!(block, "water" | "lava") { level } else { 0 };
        let tall = boxes.iter().any(|b| b[4] > 1.0);
        let old_lives = matches!(self.kind, Kind::Crop | Kind::Stem | Kind::Berry | Kind::Farmland | Kind::Cane | Kind::Cactus | Kind::Sapling | Kind::Fire) || block == "grass_block";
        let old_gives_way = fluid && !wet || matches!(block, "short_grass" | "tall_grass" | "fern" | "large_fern" | "vine" | "dead_bush" | "short_dry_grass" | "tall_dry_grass" | "bush" | "fire" | "soul_fire") || &*s.name == "snow[layers=1]";
        Self {
            hardness: if fluid && !wet { -1.0 } else { self.hardness },
            lives: if whole { s.flags & LIVES != 0 } else { old_lives },
            opaque: s.flags & OPAQUE != 0,
            opacity: s.opacity,
            glow: s.glow,
            outline,
            reach,
            fluid,
            wet,
            amount: if !fluid { 0 } else if level == 0 || level >= 8 { 8 } else { 8 - level },
            falling: fluid && level >= 8,
            gives_way: if whole { s.flags & YIELDS != 0 } else { old_gives_way },
way: Way::of(&Self { fluid, ..self.clone() }, &s.name, properties, tall, &boxes),
            site: crate::mobs::goals::Site::of(&s.name),
            boxes,
            ..self
        }
    }
    /// Whether something small can stand on it, or hang from it.
    pub fn bears(&self, under: bool) -> bool {
        self.solid() || self.kind != Kind::Leaves && self.boxes.iter().any(|b| (if under { b[1] == 0.0 } else { b[4] == 1.0 || b[4] == 1.5 }) && b[0] <= 0.4375 && b[3] >= 0.5625 && b[2] <= 0.4375 && b[5] >= 0.5625)
    }
    /// Whether it holds up a plant or a torch and stops water: a whole block.
    pub fn solid(&self) -> bool {
        self.opaque || self.boxes.contains(&[0.0, 0.0, 0.0, 1.0, 1.0, 1.0])
    }
}

/// The world as mobs, the player and the pointer see it.
pub trait World {
    /// `None` where nothing is loaded.
    fn block(&self, x: i32, y: i32, z: i32) -> Option<u16>;
    /// Sky and block light.
    fn light(&self, x: i32, y: i32, z: i32) -> (u8, u8);
    fn blocks(&self) -> &Blocks;
    /// The lowest block, and the first above the highest.
    fn heights(&self) -> (i32, i32);

    /// Calls `each` with the blocks at places of one column that hold any; faster than one by one.
    fn probe(&self, places: &[[i32; 3]], each: &mut dyn FnMut([i32; 3], u16)) {
        for &p in places {
            if let Some(id) = self.block(p[0], p[1], p[2]).filter(|&b| b != 0) {
                each(p, id);
            }
        }
    }
    /// Whether any of the blocks from one corner to the other is one of `wanted`, numbers that follow each other.
    fn any(&self, from: [i32; 3], to: [i32; 3], wanted: std::ops::RangeInclusive<u16>) -> bool {
        (from[1]..=to[1]).any(|y| (from[2]..=to[2]).any(|z| (from[0]..=to[0]).any(|x| self.block(x, y, z).is_some_and(|b| wanted.contains(&b)))))
    }
    /// The colour of grass there, which tells the climate.
    fn grass(&self, _x: i32, _z: i32) -> Option<[u8; 3]> {
        None
    }
    /// The biome of a place, by its number in `format::BIOMES`.
    fn biome(&self, _p: [i32; 3]) -> u8 {
        crate::format::NOWHERE
    }
    /// The building of its own inhabitants that a place is in.
    fn built(&self, _p: [i32; 3]) -> Option<&str> {
        None
    }
    /// The first height of a column above which there is nothing.
    fn top(&self, x: i32, z: i32) -> Option<i32> {
        self.block(x, self.heights().0, z).map(|_| self.heights().1)
    }
    /// The highest block of a column that a map shows, and how deep the water is there. `none`: what it does not show.
    fn skyline(&self, x: i32, z: i32, none: &dyn Fn(u16) -> bool) -> Option<(i32, u16, i32)> {
        let floor = self.heights().0;
        let mut y = self.top(x, z)? - 1;
        while y > floor && self.block(x, y, z).is_none_or(|b| none(b)) {
            y -= 1;
        }
        let id = self.block(x, y, z)?;
        let mut deep = 0;
        if self.blocks().get(id).fluid {
            while y - deep > floor && self.info(x, y - deep, z).is_some_and(|i| i.fluid) {
                deep += 1;
            }
        }
        Some((y, id, deep))
    }
    /// Which sections of a column have something that grows or withers by itself, the lowest first, a bit each.
    fn lively(&self, _x: i32, _z: i32) -> u64 {
        !0
    }
    /// The nearest wreck or ruin that a dolphin may lead to.
    fn treasure(&self, _p: [i32; 3]) -> Option<[i32; 3]> {
        None
    }
    /// Who and what the buildings of a column came with.
    fn dwellers(&self, _x: i32, _z: i32) -> &[crate::format::Dweller] {
        &[]
    }
    fn info(&self, x: i32, y: i32, z: i32) -> Option<&Info> {
        self.block(x, y, z).map(|b| self.blocks().get(b))
    }
}
/// A world that can be changed. Light and meshes follow by themselves.
/// The sea's level in the overworld.
pub const SEA: i32 = 63;

pub trait Land: World {
    fn set(&mut self, x: i32, y: i32, z: i32, id: u16) -> bool;
    fn world(&self) -> &dyn World;
    /// Mends the light of all that was set since the last time, once a tick.
    fn lighten(&mut self) {}
    /// Tells whether what changes from here on does so by itself, as plants grow: nobody waits to see that far away.
    fn nature(&mut self, _on: bool) {}
    /// The table of a chest that nobody has opened, which it gives once.
    fn unlock(&mut self, _at: [i32; 3]) -> Option<String> {
        None
    }
    /// The full name of a state, properties and all.
    fn name(&self, id: u16) -> String {
        self.blocks().names[id as usize].to_string()
    }
}

/// `Blocks.java`: friction, speed and jump factors, bounces, and what holds one back inside.
fn feel(block: &str) -> Feel {
    let f = Feel::default();
    match block {
        "ice" | "packed_ice" | "frosted_ice" => Feel { friction: 0.98, ..f },
        "blue_ice" => Feel { friction: 0.989, ..f },
        "slime_block" => Feel { friction: 0.8, bounce: 1.0, ..f },
        "honey_block" => Feel { speed: 0.4, jump: 0.5, ..f },
        "soul_sand" => Feel { speed: 0.4, ..f },
        "cobweb" => Feel { hold: [0.25, 0.05, 0.25], ..f },
        "sweet_berry_bush" => Feel { hold: [0.8, 0.75, 0.8], ..f },
        "powder_snow" => Feel { hold: crate::player::POWDER, ..f },
        _ if block.ends_with("_bed") => Feel { bounce: 0.66, ..f },
        _ => f,
    }
}

impl<T: World + ?Sized> crate::player::Ground for T {
    fn boxes(&self, x: i32, y: i32, z: i32, each: &mut dyn FnMut([f32; 6])) {
        match self.block(x, y, z) {
            None => each([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]),
            Some(0) => {}
            Some(id) => self.blocks().get(id).boxes.iter().for_each(|b| each(*b)),
        }
    }
    fn liquid(&self, x: i32, y: i32, z: i32) -> Option<crate::player::Liquid> {
        self.info(x, y, z).filter(|i| i.fluid).map(|i| crate::player::Liquid { lava: i.lava, amount: i.amount, falling: i.falling })
    }
    fn climbs(&self, x: i32, y: i32, z: i32) -> bool {
        self.info(x, y, z).is_some_and(|i| i.climbs)
    }
    fn feel(&self, x: i32, y: i32, z: i32) -> Feel {
        self.info(x, y, z).map_or(Feel::default(), |i| i.feel)
    }
}

/// What the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub at: [i32; 3],
    /// The face that was hit, in the order of [`crate::DIRS`].
    pub face: usize,
    pub distance: f64,
    pub point: [f64; 3],
}

/// Where a ray enters a box: the distance along `dir` and the axis it came in on.
pub fn enter(from: [f64; 3], dir: [f64; 3], b: [f64; 6]) -> Option<(f64, usize)> {
    let (mut near, mut far, mut axis) = (f64::NEG_INFINITY, f64::INFINITY, 0);
    for i in 0..3 {
        if dir[i].abs() < 1e-9 {
            if from[i] < b[i] || from[i] > b[i + 3] {
                return None;
            }
            continue;
        }
        let (a, c) = ((b[i] - from[i]) / dir[i], (b[i + 3] - from[i]) / dir[i]);
        if a.min(c) > near {
            (near, axis) = (a.min(c), i);
        }
        far = far.min(a.max(c));
    }
    (near <= far && far >= 0.0).then_some((near.max(0.0), axis))
}

/// Walks the blocks along a ray of length `reach`, nearest first, until `each` returns something.
fn walk<T>(from: [f64; 3], dir: [f64; 3], reach: f64, mut each: impl FnMut([i32; 3]) -> Option<T>) -> Option<T> {
    let mut at = from.map(|v| v.floor() as i32);
    let step = dir.map(|d| if d > 0.0 { 1 } else { -1 });
    let delta = dir.map(|d| if d.abs() < 1e-9 { f64::INFINITY } else { 1.0 / d.abs() });
    let mut next: [f64; 3] = std::array::from_fn(|i| if delta[i].is_infinite() { f64::INFINITY } else { (if dir[i] > 0.0 { at[i] as f64 + 1.0 - from[i] } else { from[i] - at[i] as f64 }) * delta[i] });
    loop {
        if let Some(t) = each(at) {
            return Some(t);
        }
        let i = if next[0] < next[1] && next[0] < next[2] { 0 } else if next[1] < next[2] { 1 } else { 2 };
        if next[i] > reach {
            return None;
        }
        at[i] += step[i];
        next[i] += delta[i];
    }
}

/// The block looked at from `from` along the unit vector `dir`; liquids are looked through.
pub fn aim(w: &dyn World, from: [f64; 3], dir: [f64; 3], reach: f64) -> Option<Hit> {
    point(w, from, dir, reach, false)
}
/// As [`aim`], but stopping at the source of a liquid, for buckets.
pub fn point(w: &dyn World, from: [f64; 3], dir: [f64; 3], reach: f64, wet: bool) -> Option<Hit> {
    walk(from, dir, reach, |at| {
        let i = w.info(at[0], at[1], at[2])?;
        if i.block.is_empty() || i.fluid && !i.wet && !(wet && i.amount == 8 && !i.falling) {
            return None;
        }
        let meet = |o: &[f32; 6]| enter(from, dir, std::array::from_fn(|i| o[i].min(1.0) as f64 + at[i % 3] as f64));
        // Something in several parts can be looked through between them.
        // The water something stands in is there to be scooped up too.
        let scoop = (wet && i.wet).then(|| meet(&[0.0, 0.0, 0.0, 1.0, 0.89, 1.0])).flatten();
        let near = if i.reach.len() > 1 { i.reach.iter().filter_map(meet).min_by(|a, b| a.0.total_cmp(&b.0)) } else { meet(&i.outline) };
        let near = near.into_iter().chain(scoop).min_by(|a, b| a.0.total_cmp(&b.0));
        let (distance, axis) = near.filter(|n| n.0 <= reach)?;
        let face = [[4, 5], [0, 1], [2, 3]][axis][(dir[axis] < 0.0) as usize];
        Some(Hit { at, face, distance, point: std::array::from_fn(|i| from[i] + dir[i] * distance) })
    })
}

/// `ServerExplosion.getSeenPercent`: how much of a body standing at `feet` can be seen from there.
pub fn exposure(w: &dyn World, from: [f64; 3], feet: [f64; 3], [wide, high]: [f32; 2]) -> f32 {
    let size = [wide as f64, high as f64, wide as f64];
    let step = size.map(|s| 1.0 / (s * 2.0 + 1.0));
    let off = step.map(|s| (1.0 - (1.0 / s).floor() * s) / 2.0);
    let along = |i: usize| (0..).map(move |n| n as f64 * step[i]).take_while(|&t| t <= 1.0);
    let low = [feet[0] - size[0] / 2.0, feet[1], feet[2] - size[2] / 2.0];
    let (mut seen, mut all) = (0, 0);
    for x in along(0) {
        for y in along(1) {
            for z in along(2) {
                let p = [low[0] + size[0] * x + off[0], low[1] + size[1] * y, low[2] + size[2] * z + off[2]];
                seen += clear(w, p, from) as i32;
                all += 1;
            }
        }
    }
    seen as f32 / all.max(1) as f32
}
/// How far one gets from a point that way before something solid, `most` at the most.
pub fn way_to(w: &dyn World, a: [f64; 3], dir: [f64; 3], most: f64) -> f64 {
    let mut near = most;
    walk(a, dir, most, |at| {
        let i = w.info(at[0], at[1], at[2])?;
        let far = i.boxes.iter().filter_map(|o| enter(a, dir, std::array::from_fn(|i| o[i] as f64 + at[i % 3] as f64))).map(|e| e.0.max(0.0)).fold(f64::MAX, f64::min);
        (far < most).then(|| near = near.min(far))
    });
    near
}
/// Whether nothing solid stands between two points.
pub fn clear(w: &dyn World, a: [f64; 3], b: [f64; 3]) -> bool {
    let d: [f64; 3] = std::array::from_fn(|i| b[i] - a[i]);
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if l < 1e-6 {
        return true;
    }
    let dir = d.map(|v| v / l);
    walk(a, dir, l, |at| {
        let Some(i) = w.info(at[0], at[1], at[2]) else { return Some(()) };
        i.boxes.iter().any(|o| enter(a, dir, std::array::from_fn(|i| o[i] as f64 + at[i % 3] as f64)).is_some_and(|e| e.0 < l)).then_some(())
    })
    .is_none()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::format::{CUTOUT, TRANSLUCENT, lay};
    use crate::mesh::box_quads;

    fn cube(name: &str) -> State {
        State { name: name.into(), flags: OPAQUE, opacity: 15, boxes: [[0, 0, 0, 32, 32, 32]].into(), quads: lay(box_quads([0, 0, 0, 32, 32, 32], [0; 6], [0; 6])), ..Default::default() }
    }
    pub fn states() -> Vec<State> {
        let mut all = vec![State::default(), cube("stone"), cube("dirt"), cube("grass_block"), cube("cobblestone"), cube("sand"), cube("bedrock"), cube("oak_log[axis=x]"), cube("oak_log[axis=y]"), cube("oak_log[axis=z]")];
        all.push(State { name: "torch".into(), flags: CUTOUT, glow: 14, quads: lay(box_quads([14, 0, 14, 18, 20, 18], [0; 6], [0; 6])), ..Default::default() });
        all.push(State { name: "oak_slab[type=bottom]".into(), boxes: [[0, 0, 0, 32, 16, 32]].into(), quads: lay(box_quads([0, 0, 0, 32, 16, 32], [0; 6], [0; 6])), ..Default::default() });
        for level in 0..9 {
            all.push(State { name: format!("water[level={level}]").into(), flags: FLUID | TRANSLUCENT, opacity: 1, group: 99, quads: lay(box_quads([0, 0, 0, 32, 32, 32], [0; 6], [0; 6])), ..Default::default() });
        }
        for level in 0..9 {
            all.push(State { name: format!("lava[level={level}]").into(), flags: FLUID, opacity: 1, group: 98, glow: 15, quads: lay(box_quads([0, 0, 0, 32, 32, 32], [0; 6], [0; 6])), ..Default::default() });
        }
        all.extend(["white_wool", "oak_planks", "obsidian", "crafting_table", "oak_leaves", "tnt"].map(cube));
        all.push(State { flags: CUTOUT, quads: lay(box_quads([4, 0, 4, 28, 24, 28], [0; 6], [0; 6])), name: "oak_sapling".into(), ..Default::default() });
        let part = |name: String, boxes: Vec<[i16; 6]>| State { name: name.into(), quads: lay(boxes.iter().flat_map(|&b| box_quads(b, [0; 6], [0; 6]))), boxes: boxes.into(), ..Default::default() };
        let sides = ["north", "south", "west", "east"];
        for f in sides {
            for (half, hinge, open) in [("lower", "left", "false"), ("lower", "left", "true"), ("upper", "left", "false"), ("upper", "left", "true"), ("lower", "right", "false"), ("lower", "right", "true"), ("upper", "right", "false"), ("upper", "right", "true")] {
                all.push(part(format!("oak_door[facing={f},half={half},hinge={hinge},open={open}]"), vec![if open == "true" { [0, 0, 0, 6, 32, 32] } else { [0, 0, 26, 32, 32, 32] }]));
            }
            all.push(State { flags: CUTOUT, ..part(format!("wall_torch[facing={f}]"), vec![]) });
            all.push(part(format!("ladder[facing={f}]"), vec![[0, 0, 26, 32, 32, 32]]));
            for shape in ["straight", "inner_left", "inner_right", "outer_left", "outer_right"] {
                all.push(part(format!("oak_stairs[facing={f},half=bottom,shape={shape}]"), vec![[0, 0, 0, 32, 16, 32]]));
            }
            for lit in ["false", "true"] {
                all.push(State { name: format!("furnace[facing={f},lit={lit}]").into(), glow: if lit == "true" { 13 } else { 0 }, ..cube("") });
            }
            for half in ["single", "left", "right"] {
                all.push(part(format!("chest[facing={f},type={half}]"), vec![[2, 0, 2, 30, 28, 30]]));
            }
        }
        for i in 0..16 {
            let on = |b: i32| i >> b & 1 != 0;
            all.push(part(format!("oak_fence[east={},north={},south={},west={}]", on(3), on(0), on(1), on(2)), vec![[12, 0, 12, 20, 48, 20]]));
        }
        for age in 0..8 {
            all.push(State { flags: CUTOUT, ..part(format!("wheat[age={age}]"), vec![]) });
        }
        for m in [0, 7] {
            all.push(part(format!("farmland[moisture={m}]"), vec![[0, 0, 0, 32, 30, 32]]));
        }
        all.push(part("oak_slab[type=top]".into(), vec![[0, 16, 0, 32, 32, 32]]));
        all.push(cube("oak_slab[type=double]"));
        all.push(cube("magma_block"));
        all.extend((0..9).map(|l| cube(&format!("composter[level={l}]"))));
        for f in ["north", "east", "south", "west"] {
            all.push(State { flags: CUTOUT, ..part(format!("vine[{f}=true]"), vec![]) });
        }
        // A chest under water: the water's own faces first.
        all.push(State { flags: FLUID | TRANSLUCENT | SOAKED, group: 99, quads: lay([box_quads([0, 0, 0, 32, 32, 32], [0; 6], [0; 6]), box_quads([2, 0, 2, 30, 28, 30], [0; 6], [0; 6])].concat()), ..part("chest[facing=north,waterlogged=true]".into(), vec![[2, 0, 2, 30, 28, 30]]) });
        for p in ["head", "foot"] {
            all.push(part(format!("red_bed[facing=north,occupied=false,part={p}]"), vec![[0, 0, 0, 32, 18, 32]]));
        }
        all
    }
    /// A small world for tests: grass at y 63 over dirt, and whatever is set on it.
    pub struct Field {
        pub blocks: Blocks,
        pub set: HashMap<[i32; 3], u16>,
        pub sky: u8,
    }
    impl Field {
        pub fn new() -> Self {
            Self { blocks: Blocks::new(&states()), set: HashMap::new(), sky: 15 }
        }
        pub fn id(&self, n: &str) -> u16 {
            self.blocks.state(n).unwrap()
        }
        pub fn put(&mut self, at: [i32; 3], n: &str) {
            let id = self.id(n);
            self.set.insert(at, id);
        }
    }
    impl World for Field {
        fn block(&self, x: i32, y: i32, z: i32) -> Option<u16> {
            if x.abs() > 200 || z.abs() > 200 {
                return None;
            }
            Some(self.set.get(&[x, y, z]).copied().unwrap_or(match y {
                63 => self.blocks.grass,
                ..63 => self.blocks.dirt,
                _ => 0,
            }))
        }
        fn light(&self, _: i32, _: i32, _: i32) -> (u8, u8) {
            (self.sky, 0)
        }
        fn blocks(&self) -> &Blocks {
            &self.blocks
        }
        fn heights(&self) -> (i32, i32) {
            (0, 128)
        }
    }
    impl Land for Field {
        fn set(&mut self, x: i32, y: i32, z: i32, id: u16) -> bool {
            self.set.insert([x, y, z], id);
            true
        }
        fn world(&self) -> &dyn World {
            self
        }
    }

    #[test]
    fn the_pointer_finds_the_face_it_looks_at() {
        let mut w = Field::new();
        let down = aim(&w, [0.5, 65.6, 0.5], [0.0, -1.0, 0.0], 5.0).unwrap();
        assert_eq!((down.at, down.face), ([0, 63, 0], 1));
        assert!((down.distance - 1.6).abs() < 1e-9);
        w.put([3, 65, 0], "stone");
        let east = aim(&w, [0.5, 65.5, 0.5], [1.0, 0.0, 0.0], 5.0).unwrap();
        assert_eq!((east.at, east.face), ([3, 65, 0], 4));
        assert!(aim(&w, [0.5, 65.5, 0.5], [1.0, 0.0, 0.0], 2.0).is_none());
        // Past a torch's own small box, and through water.
        w.put([2, 65, 0], "torch");
        assert_eq!(aim(&w, [0.5, 65.9, 0.1], [1.0, 0.0, 0.0], 5.0).unwrap().at, [3, 65, 0]);
        assert_eq!(aim(&w, [0.5, 65.3, 0.5], [1.0, 0.0, 0.0], 5.0).unwrap().at, [2, 65, 0]);
        w.put([1, 65, 0], "water[level=0]");
        assert_eq!(aim(&w, [0.5, 65.3, 0.5], [1.0, 0.0, 0.0], 5.0).unwrap().at, [2, 65, 0]);
    }
    /// From every angle, against a slow walk in tiny steps.
    #[test]
    fn the_pointer_misses_nothing_at_any_angle() {
        let mut w = Field::new();
        let mut r = crate::random::Random::new(3);
        for _ in 0..500 {
            let at = [r.int(13) - 6, 62 + r.int(9), r.int(13) - 6];
            w.put(at, ["stone", "torch", "oak_slab[type=bottom]"][r.int(3) as usize]);
        }
        for i in 0..4000 {
            // Some from the middle of blocks and straight along them, where rays run along edges.
            let from = if i % 3 == 0 { [0.5, 66.62, 0.5] } else { [r.double() * 6.0 - 3.0, 64.0 + r.double() * 4.0, r.double() * 6.0 - 3.0] };
            let (yaw, pitch) = if i % 5 == 0 { (r.int(8) as f32 * std::f32::consts::FRAC_PI_4, r.int(3) as f32 * 0.775) } else { (r.float() * 6.283, r.float() * 3.1 - 1.55) };
            let dir = crate::math::forward(yaw, pitch).map(f64::from);
            let slow = (0..10000).map(|s| s as f64 * 0.0005).find(|t| {
                let p: [f64; 3] = std::array::from_fn(|i| from[i] + dir[i] * t);
                let b = p.map(|v| v.floor() as i32);
                let o = w.info(b[0], b[1], b[2]).unwrap().outline;
                w.block(b[0], b[1], b[2]) != Some(0) && (0..3).all(|i| p[i] - b[i] as f64 >= o[i] as f64 + 1e-4 && p[i] - b[i] as f64 <= o[i + 3] as f64 - 1e-4)
            });
            let hit = aim(&w, from, dir, 5.0);
            if let Some(t) = slow {
                let h = hit.unwrap_or_else(|| panic!("nothing found from {from:?} along {dir:?}, there is a block at {t}"));
                assert!(h.distance <= t + 1e-3, "from {from:?} along {dir:?}: {h:?}, not {t}");
            }
        }
    }
    #[test]
    fn walls_block_sight_and_torches_do_not() {
        let mut w = Field::new();
        w.put([3, 65, 0], "torch");
        assert!(clear(&w, [0.5, 65.5, 0.5], [8.5, 65.5, 0.5]));
        w.put([5, 65, 0], "stone");
        assert!(!clear(&w, [0.5, 65.5, 0.5], [8.5, 65.5, 0.5]));
    }
    #[test]
    fn what_mining_gives() {
        let b = Blocks::new(&states());
        let of = |n: &str| b.info[b.get(b.state(n).unwrap()).loot as usize].block;
        assert_eq!((of("stone"), of("grass_block"), of("sand")), ("cobblestone".into(), "dirt".into(), "sand".into()));
    }
}
