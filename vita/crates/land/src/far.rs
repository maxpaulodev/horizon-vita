//! Land seen from so far off that nobody makes it: the generator tells how high it is and what it is made of, and trees
//! stand about as thick as the biome has them. Where they stand comes from a sum over the place, as in Horizon's own far
//! terrain (`vanillagen/lod/vegetation.rs`), so that a wood does not change while one looks at it.
use crate::{Land, Maker, bare, tables};
use horizon_vita_core::far::{Cell, Key, Looks, Place, SIDE, Sort, span, width};
use crate::MIN_SECTION;
use horizon_vita_core::mesh::Models;
use horizon_world::registry::{BlockRegistry, BlockStateId};
use horizon_world::worldgen::biome::BiomeId;
use horizon_world::worldgen::generator::GeneratorData;
use serde_json::Value;

#[derive(Clone, Copy, Debug)]
struct Tree {
    leaves: u16,
    height: i32,
    /// How much higher it may be.
    more: i32,
    radius: i32,
    /// Trees of the kind in a chunk, and how deep the water may be they stand in.
    count: f64,
    depth: i32,
}
/// What grows in each of the generator's biomes.
struct Trees(Vec<Vec<Tree>>);

/// All that is worked out once for the far view: the trees, a layer of snow, and what a tree stands on.
pub(crate) struct Grown {
    trees: Trees,
    snow: Option<u16>,
    soil: Vec<bool>,
    /// Ice, and where water lies under it.
    ice: Option<u16>,
    cold: Vec<bool>,
}
impl Grown {
    fn new(land: &Land) -> Self {
        const SOIL: [&str; 11] = ["grass_block", "dirt", "coarse_dirt", "podzol", "mycelium", "rooted_dirt", "moss_block", "pale_moss_block", "mud", "muddy_mangrove_roots", "snow_block"];
        const COLD: [&str; 10] = ["snowy_plains", "ice_spikes", "snowy_taiga", "snowy_beach", "snowy_slopes", "grove", "jagged_peaks", "frozen_peaks", "frozen_river", "ice_caves"];
        let own = |n: &str| land.registry.default_state(&format!("minecraft:{n}")).map(|s| land.states[s.0 as usize]).filter(|s| *s != 0);
        let mut soil = vec![false; u16::MAX as usize + 1];
        for i in 0..land.registry.len() {
            let name = land.registry.state(BlockStateId(i as u32)).map_or("", |s| &*s.name);
            soil[land.states[i] as usize] |= SOIL.contains(&bare(name));
        }
        Self { trees: Trees::new(&land.data, land.registry, &land.states), snow: own("snow"), soil, ice: own("ice"), cold: land.data.biome_names().iter().map(|n| COLD.contains(&bare(n))).collect() }
    }
}

/// The middle of what a number in the data may come to.
fn mean(v: &Value) -> f64 {
    if let Some(n) = v.as_f64() {
        return n;
    }
    if let Some(all) = v["distribution"].as_array() {
        let weight = |e: &Value| e["weight"].as_f64().unwrap_or(0.0);
        let total: f64 = all.iter().map(weight).sum();
        if total > 0.0 {
            return all.iter().map(|e| mean(&e["data"]) * weight(e)).sum::<f64>() / total;
        }
    }
    (v["min_inclusive"].as_f64().unwrap_or(0.0) + v["max_inclusive"].as_f64().unwrap_or(0.0)) / 2.0
}
struct Gather<'a> {
    data: &'a GeneratorData,
    registry: &'a BlockRegistry,
    states: &'a [u16],
}
impl Gather<'_> {
    fn block(&self, v: &Value) -> Option<u16> {
        let name = v.as_str().or_else(|| v["id"].as_str()).or_else(|| v["Name"].as_str())?;
        self.states.get(self.registry.default_state(name)?.0 as usize).copied()
    }
    /// The first block a provider names, however deep.
    fn provides(&self, v: &Value) -> Option<u16> {
        match v {
            Value::Array(all) => all.iter().find_map(|v| self.provides(v)),
            Value::Object(o) => self.block(v).or_else(|| o.values().find_map(|v| self.provides(v))),
            _ => None,
        }
    }
    fn placed(&self, v: &Value, (mut count, mut water): (f64, i32), depth: usize, out: &mut Vec<Tree>) {
        if let Some(text) = v.as_str().and_then(|n| self.data.placed_feature_json(n)) {
            return serde_json::from_str(text).map_or((), |v| self.placed(&v, (count, water), depth + 1, out));
        }
        for m in v["placement"].as_array().into_iter().flatten() {
            match bare(m["type"].as_str().unwrap_or("")) {
                "count" | "count_on_every_layer" => count *= mean(&m["count"]),
                "rarity_filter" => count /= m["chance"].as_f64().unwrap_or(1.0).max(1.0),
                "surface_water_depth_filter" => water = m["max_water_depth"].as_i64().unwrap_or(0) as i32,
                _ => {}
            }
        }
        self.configured(&v["feature"], (count, water), depth + 1, out);
    }
    fn configured(&self, v: &Value, (count, water): (f64, i32), depth: usize, out: &mut Vec<Tree>) {
        if depth > 12 || count <= 0.0 {
            return;
        }
        if let Some(text) = v.as_str().and_then(|n| self.data.configured_feature_json(n)) {
            return serde_json::from_str(text).map_or((), |v| self.configured(&v, (count, water), depth + 1, out));
        }
        let c = if v["config"].is_object() { &v["config"] } else { v };
        let own = |of: &str| self.states.get(self.registry.default_state(of).map_or(0, |s| s.0 as usize)).copied();
        match bare(v["type"].as_str().unwrap_or("")) {
            "tree" => {
                let Some(leaves) = self.provides(&c["foliage_provider"]) else { return };
                let trunk = &c["trunk_placer"];
                let int = |key: &str, or: i64| trunk[key].as_i64().unwrap_or(or) as i32;
                // The great ones find no room where others stand already.
                let great = ["mega", "giant"].iter().any(|n| trunk["type"].as_str().is_some_and(|t| t.contains(n)));
                let count = if great { count * 0.35 } else { count };
                out.push(Tree { leaves, height: int("base_height", 5), more: int("height_rand_a", 0) + int("height_rand_b", 0), radius: (mean(&c["foliage_placer"]["radius"]) - 0.1).round().clamp(2.0, 6.0) as i32, count, depth: water });
            }
            // One stalk each, but they come by the hundred.
            "bamboo" => out.extend(own("minecraft:bamboo").map(|leaves| Tree { leaves, height: 9, more: 6, radius: 3, count: 7.0, depth: 0 })),
            "spike" => out.extend(self.provides(&c["state"]).or_else(|| own("minecraft:packed_ice")).map(|leaves| Tree { leaves, height: 9, more: 5, radius: 2, count, depth: 0 })),
            "huge_red_mushroom" | "huge_brown_mushroom" => out.extend(self.provides(&c["cap_provider"]).map(|leaves| Tree { leaves, height: 5, more: 3, radius: 3, count, depth: 0 })),
            "random_selector" => {
                let mut left = count;
                for e in c["features"].as_array().into_iter().flatten() {
                    let chance = e["chance"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0);
                    self.placed(&e["feature"], (left * chance, water), depth + 1, out);
                    left *= 1.0 - chance;
                }
                self.placed(&c["default"], (left, water), depth + 1, out);
            }
            "random_boolean_selector" => ["feature_true", "feature_false"].iter().for_each(|k| self.placed(&c[*k], (count / 2.0, water), depth + 1, out)),
            "simple_random_selector" => {
                let all = c["features"].as_array().map_or(&[][..], |a| a);
                all.iter().for_each(|f| self.placed(f, (count / all.len() as f64, water), depth + 1, out));
            }
            _ => {}
        }
    }
}
impl Trees {
    fn new(data: &GeneratorData, registry: &BlockRegistry, states: &[u16]) -> Self {
        let g = Gather { data, registry, states };
        Self((0..data.biome_names().len()).map(|i| {
            let mut all = Vec::new();
            if let Ok(v) = serde_json::from_str::<Value>(data.biome_json(BiomeId(i as u32))) {
                v["features"].as_array().into_iter().flatten().flat_map(|s| s.as_array().into_iter().flatten()).for_each(|f| g.placed(f, (1.0, 0), 0, &mut all));
            }
            // What stands under others is not seen, and what is rare neither.
            all.retain(|t| t.count > 0.02);
            all
        }).collect())
    }
    /// The crown over a place, if there is one: its leaves and how far they reach above the ground.
    fn over(&self, biome: usize, seed: u64, x: i32, z: i32, water: i32) -> Option<(u16, i32)> {
        let trees = self.0.get(biome).filter(|t| !t.is_empty())?;
        let total: f64 = trees.iter().map(|t| t.count).sum();
        let part = |n: u64| n as u32 as f64 / u32::MAX as f64;
        let reach = trees.iter().map(|t| t.radius).max().unwrap_or(2);
        let mut best = None;
        for cz in (z - reach).div_euclid(4)..=(z + reach).div_euclid(4) {
            for cx in (x - reach).div_euclid(4)..=(x + reach).div_euclid(4) {
                let n = scatter(seed, cx, cz);
                if part(n) >= (total / 16.0).min(1.0) {
                    continue;
                }
                let mut value = part(n.rotate_left(21)) * total;
                let tree = trees.iter().find(|t| {
                    value -= t.count;
                    value <= 0.0
                }).unwrap_or(&trees[trees.len() - 1]);
                let (tx, tz) = (cx * 4 + (n >> 32 & 3) as i32, cz * 4 + (n >> 34 & 3) as i32);
                let far = (x - tx).pow(2) + (z - tz).pow(2);
                // A square of leaves without its corners.
                if far > tree.radius.pow(2) + 1 || water > tree.depth {
                    continue;
                }
                let cap = ((tree.radius.pow(2) - far).max(0) as f32).sqrt().ceil() as i32;
                let top = tree.height + ((n >> 40) % (tree.more.max(0) as u64 + 1)) as i32 + cap.min(2) - 1;
                if best.is_none_or(|b: (u16, i32)| top > b.1) {
                    best = Some((tree.leaves, top));
                }
            }
        }
        best
    }
}
fn scatter(seed: u64, x: i32, z: i32) -> u64 {
    let mut n = seed ^ (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (z as u64).wrapping_mul(0xd1b5_4a32_d192_ed03);
    n = (n ^ n >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    n = (n ^ n >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    n ^ n >> 31
}

impl Maker {
    /// The squares of a tile, z first.
    pub fn far(&mut self, (level, tx, tz): Key, models: &Models, looks: &Looks) -> Result<Vec<Cell>, String> {
        let (w, n) = (width(level), SIDE as i32);
        let (x0, z0) = (tx * span(level) + w / 2, tz * span(level) + w / 2);
        let land = self.land.clone();
        let grown = land.grown.get_or_init(|| Grown::new(&land));
        let floor = MIN_SECTION * 16;
        let grid = self.worker.lod_grid(x0, z0, w, SIDE, true).map_err(|e| e.to_string())?;
        Ok(grid.into_iter().enumerate().map(|(i, (sample, spans))| {
            let Some(s) = sample else { return Cell { top: floor as i16, foot: floor as i16, ..Default::default() } };
            let (x, z) = (x0 + i as i32 % n * w, z0 + i as i32 / n * w);
            let state = |id: BlockStateId| land.states[id.0 as usize];
            let water = s.water.filter(|w| w.0 >= s.height);
            let deep = water.map_or(0, |w| w.0 - s.height);
            let crown = grown.trees.over(s.biome.0 as usize, land.seed as u64, x, z, deep).filter(|_| deep > 0 || looks.sort(state(s.state)) == Sort::Ground && grown.soil[state(s.state) as usize]);
            let icy = grown.ice.filter(|_| grown.cold.get(s.biome.0 as usize) == Some(&true));
            let tint = land.tints.get(s.biome.0 as usize).copied().unwrap_or(tables::PLAINS);
            let top = match (crown, water) {
                (Some((_, up)), _) => s.height + up - 1,
                (None, Some(w)) => w.0 - 1,
                _ => s.height - 1,
            };
            let block = |y: i32| match () {
                _ if y == s.height - 1 => state(s.state),
                _ if y < s.height => spans.iter().find(|p| (p.0..p.1).contains(&y)).map_or(0, |p| state(p.2)),
                _ if water.is_some_and(|w| y == w.0 - 1) && icy.is_some() => icy.unwrap_or(0),
                _ if water.is_some_and(|w| y < w.0) => water.map_or(0, |w| state(w.1)),
                _ => crown.map_or(0, |c| c.0),
            };
            Place { tint: &tint, models, looks }.cell(top, grown.snow.filter(|_| s.snows && looks.sort(block(top)) != Sort::Water), floor, block)
        }).collect())
    }
}
