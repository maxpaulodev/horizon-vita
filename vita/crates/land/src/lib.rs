//! New land, as Minecraft makes it: Horizon's world generator (`horizon-world`) behind the few calls the client and
//! the converter need. What it works from is a folder of tables computed from the player's own game (`tables`).
use horizon_core::nbt::{Compound, Tag};
use horizon_core::position::ChunkPos;
use horizon_vita_core::blocks::{Blocks, split};
use horizon_vita_core::format::{self, Biomes, Built, Column, Dweller, Header, NOWHERE, S, Section, Tint, index};
use horizon_world::registry::{BlockRegistry, BlockStateId};
use horizon_world::worldgen::generator::{GeneratorData, GeneratorWorker, OverworldGenerator, ProtoChunk};
use horizon_world::worldgen::live::LiveFeatures;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

pub mod tables;
mod far;
mod works;
pub use works::Works;

pub const MIN_SECTION: i32 = -4;
pub const SECTIONS: usize = 24;

/// Whether a world has the heights new land comes in.
pub fn fits(h: &Header) -> bool {
    (h.min_section, h.sections as usize) == (MIN_SECTION, SECTIONS)
}

/// The loot table of a chest that nobody has opened yet.
pub fn table(chest: &Compound) -> Option<String> {
    let find = |key: &str| chest.get(&key.into());
    let (Tag::String(id), Tag::String(table)) = (find("id")?, find("LootTable")?) else { return None };
    let (id, table) = (id.to_string_lossy(), table.to_string_lossy());
    matches!(bare(&id), "chest" | "trapped_chest" | "barrel").then(|| bare(&table).to_string())
}
fn text(c: &Compound, key: &str) -> Option<String> {
    match c.get(&key.into())? {
        Tag::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}
/// Somebody a building comes with, as its data have it: the kind, `baby` if it is one, a villager's people and trade.
fn dweller(c: &Compound) -> Option<Dweller> {
    let id = text(c, "id")?;
    let Tag::List(at) = c.get(&"Pos".into())? else { return None };
    let at: Vec<i32> = at.iter().filter_map(|v| if let Tag::Double(b) = v { Some(f64::from_bits(*b).floor() as i32) } else { None }).collect();
    let mut what = bare(&id).to_string();
    if let Some(Tag::Compound(v)) = c.get(&"VillagerData".into()) {
        for key in ["type", "profession"] {
            what += &format!(":{}", bare(&text(v, key).unwrap_or_default()));
        }
    }
    if matches!(c.get(&"Age".into()), Some(Tag::Int(a)) if *a < 0) {
        what += ":baby";
    }
    Some(Dweller { what, at: at.try_into().ok()? })
}
/// What a spawner brings forth, a trial's by the name of its plan.
fn spawner(c: &Compound) -> Option<String> {
    let id = text(c, "id")?;
    match bare(&id) {
        "mob_spawner" => {
            let Tag::Compound(data) = c.get(&"SpawnData".into())? else { return None };
            let Tag::Compound(entity) = data.get(&"entity".into())? else { return None };
            Some(format!("spawner:{}", bare(&text(entity, "id")?)))
        }
        "trial_spawner" => Some(format!("trial:{}", bare(&text(c, "normal_config")?))),
        _ => None,
    }
}
fn bare(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

/// Everything new land is made from. Kept for as long as the game runs.
pub struct Land {
    generator: OverworldGenerator,
    /// For each of the game's block states the world file's own number for it.
    states: Vec<u16>,
    /// Grass, leaves and water of each biome, by its number.
    tints: Vec<Tint>,
    /// Each biome's place in `format::BIOMES`.
    biomes: Vec<u8>,
    /// What of the game's own states gives way to what where two chunks' trees meet.
    firm: Vec<works::Firm>,
    /// Which of them grow or wither by themselves.
    lives: Vec<bool>,
    /// What of the world file's states somebody lives in: spawners, nests, hearts and shriekers.
    lairs: Vec<Option<&'static str>>,
    /// What grows where, for land seen from afar: worked out when that is first asked for.
    data: Arc<GeneratorData>,
    registry: &'static BlockRegistry,
    seed: i64,
    grown: OnceLock<far::Grown>,
    /// States the world file has nothing for, with what stands in for them.
    pub missing: Vec<String>,
}

/// The name a state goes by here: `block[a=b,c=d]`, properties in order.
pub fn state_name(registry: &BlockRegistry, id: usize) -> String {
    let s = registry.state(BlockStateId(id as u32)).expect("a registered state");
    let name = s.name.strip_prefix("minecraft:").unwrap_or(&s.name);
    let list: Vec<String> = s.properties.iter().map(|(k, v)| format!("{k}={v}")).collect();
    if list.is_empty() { name.into() } else { format!("{name}[{}]", list.join(",")) }
}

/// The tables, read.
pub struct Source {
    pub registry: &'static BlockRegistry,
    data: Arc<GeneratorData>,
}
impl Source {
    /// Takes seconds on a console. `registry`: the one that is there already, if it is.
    pub fn read(root: &Path, registry: Option<&'static BlockRegistry>) -> Result<Self, String> {
        let registry = registry.map_or_else(|| tables::registry(root), Ok)?;
        let data = GeneratorData::load(&root.join("worldgen"), registry).map_err(|e| e.to_string())?;
        Ok(Self { registry, data })
    }
    /// What grows in the finished world by the game's own recipes: trees, large mushrooms, a meadow's flowers.
    pub fn features(&self) -> Option<Arc<LiveFeatures>> {
        LiveFeatures::new(&self.data).ok().flatten().map(Arc::new)
    }
    pub fn biomes(&self) -> impl Iterator<Item = &str> {
        self.data.biome_names().iter().map(|n| &**n)
    }
}

impl Land {
    /// Readies the generator for a seed. `tints` are each biome's grass, leaves and water, by its name.
    pub fn new(source: &Source, blocks: &Blocks, tints: &tables::Tints, seed: i64) -> Result<Self, String> {
        let Source { registry, data } = source;
        let generator = OverworldGenerator::for_dimension(data.clone(), seed, "minecraft:normal", "minecraft:overworld").map_err(|e| e.to_string())?;
        let mut missing = Vec::new();
        let empty = |block: &str| matches!(block, "air" | "cave_air" | "void_air" | "structure_void" | "light" | "barrier");
        // Every block's states in the world file, for one the generator has in a state the file has not.
        let mut kin: HashMap<&str, Vec<(u16, Vec<&str>)>> = HashMap::new();
        for (i, n) in blocks.names().enumerate().skip(1).filter(|_| !blocks.whole) {
            let (block, properties) = split(n);
            kin.entry(block).or_default().push((i as u16, properties.split(',').collect()));
        }
        let states = (0..registry.len()).map(|i| {
            let block = registry.state(BlockStateId(i as u32)).map_or("", |s| s.name.strip_prefix("minecraft:").unwrap_or(&s.name));
            if empty(block) {
                return 0;
            }
            if blocks.whole {
                return i as u16;
            }
            let name = state_name(registry, i);
            let like = || {
                let own: Vec<&str> = split(&name).1.split(',').collect();
                kin.get(block)?.iter().max_by_key(|k| k.1.iter().filter(|p| own.contains(p)).count()).map(|k| k.0)
            };
            blocks.exactly(&name).or_else(like).unwrap_or_else(|| {
                if missing.last().is_none_or(|m| m != block) {
                    missing.push(block.to_string());
                }
                0
            })
        }).collect();
        let firm = (0..registry.len()).map(|i| registry.state(BlockStateId(i as u32)).map_or(works::Firm::Solid, |s| works::Firm::of(bare(&s.name)))).collect();
        let tints = source.biomes().map(|n| tints.get(n).copied().unwrap_or(tables::PLAINS)).collect();
        let biomes = source.biomes().map(|n| format::biome(bare(n))).collect();
        let lairs = blocks.names().map(|n| match split(n).0 {
            "bee_nest" => Some("hive"),
            "creaking_heart" => Some("heart"),
            "sculk_shrieker" => Some("shrieker"),
            _ => None,
        }).collect();
        Ok(Self { states, tints, biomes, firm, lives: blocks.lives.clone(), lairs, data: data.clone(), registry, seed, grown: OnceLock::new(), generator, missing })
    }
    /// Where a new player starts: a column of the ground Minecraft would choose.
    pub fn spawn(&self) -> Result<[i32; 2], String> {
        self.generator.spawn_position().map_err(|e| e.to_string())
    }
    /// One for each thread that makes land.
    pub fn maker(self: &Arc<Self>) -> Maker {
        Maker { worker: self.generator.worker(), land: self.clone() }
    }
}

/// A chunk of bare ground: rock, water and caves, before anything stands on it.
pub struct Ground(ProtoChunk);
impl Ground {
    /// Bytes it takes: blocks, their lists, heights, the rest of the land, biomes, and what stands there.
    pub fn bytes(&self) -> [usize; 6] {
        self.0.heap_bytes()
    }
    /// The game's own numbers of all its blocks, some of them more than once.
    pub fn states(&self) -> impl Iterator<Item = u32> + '_ {
        (0..SECTIONS).filter_map(|i| self.0.terrain.section(i)).flat_map(|s| (0..4096).map(|j| s.get(j).map_or(0, |id| id.0)))
    }
}

pub struct Maker {
    land: Arc<Land>,
    worker: GeneratorWorker,
}
impl Maker {
    /// Where a new player starts.
    pub fn start(&self) -> Result<[i32; 2], String> {
        self.land.spawn()
    }
    pub fn ground(&mut self, x: i32, z: i32) -> Result<Ground, String> {
        self.worker.generate_proto(ChunkPos::new(x, z)).map(Ground).map_err(|e| e.to_string())
    }
    /// The nearest of these structures (`ChunkGenerator.findNearestMapStructure`), but for those in the chunks `known`;
    /// and for a map of such a scale which of its places are water (`MapItem.renderBiomePreviewMap`).
    pub fn seek(&mut self, what: &[String], from: [i32; 3], radius: i32, known: &[[i32; 2]], scale: Option<u8>) -> horizon_vita_core::sim::Answer {
        let names: Vec<String> = what.iter().map(|n| format!("minecraft:{n}")).collect();
        let (_, at) = self.worker.locate_skipping(&names, from, radius, &|_, c| known.contains(&[c.x, c.z]))?;
        let wet = scale.map_or_else(Vec::new, |s| {
            let places: Vec<[i32; 3]> = horizon_vita_core::sim::chart_places(at, s).collect();
            // `#water_on_map_outlines`.
            let water = |n: &str| n.contains("ocean") || matches!(bare(n), "river" | "frozen_river" | "swamp" | "mangrove_swamp");
            self.worker.noise_biomes(&places).into_iter().map(|b| b.is_some_and(|b| water(&b))).collect()
        });
        Some((at, wet))
    }
    /// The finished chunk in this client's form, still without light.
    pub fn column(&self, g: &Ground) -> Column {
        let (chunk, at) = (&g.0, g.0.position());
        let top = (0..256).map(|i| chunk.surface_height(at.x * 16 + i % 16, at.z * 16 + i / 16)).max().unwrap_or(0);
        let high = ((top - MIN_SECTION * 16 + 15) / 16).clamp(0, SECTIONS as i32) as usize;
        let mut sections: Vec<Option<Section>> = Vec::with_capacity(SECTIONS);
        for i in 0..SECTIONS {
            let from = chunk.terrain.section(i).filter(|_| i < high);
            sections.push(from.map(|from| {
                let mut s = Section::new(0);
                for (j, b) in s.blocks.iter_mut().enumerate() {
                    // Both are numbered by height, then z, then x.
                    *b = from.get(j).map_or(0, |id| self.land.states[id.0 as usize]);
                }
                s
            }));
        }
        debug_assert_eq!(index(1, 2, 3), 2 << 8 | 3 << 4 | 1);
        let tints = std::array::from_fn(|i| {
            let (x, z) = (at.x * 16 + i as i32 % 4 * 4 + 2, at.z * 16 + i as i32 / 4 * 4 + 2);
            let biome = chunk.biome_id_at(x, chunk.surface_height(x, z), z);
            self.land.tints.get(biome.0 as usize).copied().unwrap_or(tables::PLAINS)
        });
        debug_assert_eq!(S, 16);
        let loot = chunk.block_entities.iter().filter_map(|(at, data)| Some((*at, table(data)?))).collect();
        let named = |x: i32, y: i32, z: i32| self.land.biomes.get(chunk.biome_id_at(x, y, z).0 as usize).copied().unwrap_or(NOWHERE);
        let corner = |i: usize| (at.x * 16 + i as i32 % 4 * 4 + 2, at.z * 16 + i as i32 / 4 * 4 + 2);
        let biomes = Biomes {
            top: std::array::from_fn(|i| {
                let (x, z) = corner(i);
                named(x, chunk.surface_height(x, z), z)
            }),
            deep: (0..SECTIONS as i32).map(|s| std::array::from_fn(|i| named(at.x * 16 + (i as i32 & 1) * 8 + 4, (MIN_SECTION + s) * 16 + (i as i32 >> 2) * 8 + 4, at.z * 16 + (i as i32 >> 1 & 1) * 8 + 4))).collect(),
        };
        let mut dwellers: Vec<Dweller> = chunk.entities.iter().filter_map(dweller).filter(|d| (d.at[0] >> 4, d.at[2] >> 4) == (at.x, at.z)).collect();
        dwellers.extend(chunk.block_entities.iter().filter_map(|(p, data)| Some(Dweller { what: spawner(data)?, at: *p })));
        for (i, s) in sections.iter().enumerate() {
            for (j, b) in s.iter().flat_map(|s| s.blocks.iter().enumerate()) {
                if let Some(what) = self.land.lairs[*b as usize] {
                    let j = j as i32;
                    dwellers.push(Dweller { what: what.into(), at: [at.x * 16 + (j & 15), (MIN_SECTION + i as i32) * 16 + (j >> 8), at.z * 16 + (j >> 4 & 15)] });
                }
            }
        }
        let built = chunk.structures().into_iter().filter_map(|(name, _, lo, hi)| {
            let what = bare(name);
            matches!(what, "swamp_hut" | "monument" | "pillager_outpost" | "trial_chambers" | "ancient_city" | "shipwreck" | "shipwreck_beached" | "ocean_ruin_cold" | "ocean_ruin_warm").then(|| Built { what: what.into(), lo, hi })
        }).collect();
        let mut c = Column { x: at.x, z: at.z, sections, tints, loot, biomes: Some(biomes), dwellers, built, lively: 0 };
        c.enliven(&self.land.lives);
        c
    }
}

