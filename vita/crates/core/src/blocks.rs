//! What the game knows of each block beyond its looks: hardness, tools, drops, sounds and how it behaves.
//! Worked out from the names in the world file, so an imported world plays by the same rules as the demo.
use crate::format::{FLUID, OPAQUE, State};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    None,
    Pickaxe,
    Axe,
    Shovel,
    Sword,
    Shears,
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
/// What a mob makes of a block on its way (Horizon's `PathType`, the ones these worlds need).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Way {
    #[default]
    Open,
    Blocked,
    Water,
    Lava,
    Fence,
}

#[derive(Clone, Debug, Default)]
pub struct Info {
    /// The name without its properties.
    pub block: String,
    pub hardness: f32,
    pub tool: Tool,
    /// Drops nothing, and mines slowly, without its tool.
    pub needs_tool: bool,
    pub material: Material,
    pub opaque: bool,
    pub opacity: u8,
    pub glow: u8,
    /// Collision boxes in blocks.
    pub boxes: Vec<[f32; 6]>,
    /// The box that is aimed at.
    pub outline: [f32; 6],
    pub fluid: bool,
    pub lava: bool,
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
}

pub struct Blocks {
    pub info: Vec<Info>,
    pub names: Vec<String>,
    ids: HashMap<String, u16>,
    /// The state each block is given out as, in the order of the world file.
    pub items: Vec<u16>,
    /// Water by amount: `[0]` falling, 1..=7 flowing, 8 the source. 0 where the world file lacks them.
    pub water: [u16; 9],
    pub dirt: u16,
    pub grass: u16,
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

fn loot(n: &str) -> Option<&str> {
    Some(match n {
        "grass_block" | "dirt_path" | "farmland" | "mycelium" | "podzol" => "dirt",
        "stone" => "cobblestone",
        "deepslate" => "cobbled_deepslate",
        _ if n.contains("leaves") || n.contains("glass") || n.contains("ice") || matches!(n, "short_grass" | "tall_grass" | "fern" | "snow" | "vine" | "cobweb") => return None,
        _ => n,
    })
}

/// `name[a=b,c=d]` as the name and what is between the brackets.
pub fn split(name: &str) -> (&str, &str) {
    name.strip_suffix(']').and_then(|n| n.split_once('[')).unwrap_or((name, ""))
}

impl Blocks {
    pub fn new(states: &[State]) -> Self {
        let mut ids: HashMap<String, u16> = HashMap::new();
        for (i, s) in states.iter().enumerate() {
            ids.entry(s.name.clone()).or_insert(i as u16);
        }
        let mut info: Vec<Info> = states.iter().map(Info::new).collect();
        info[0] = Info { gives_way: true, hardness: -1.0, ..Default::default() };
        // One state of each block is the item: the most ordinary one there is.
        let mut best: HashMap<&str, (i32, u16)> = HashMap::new();
        for (i, s) in states.iter().enumerate().skip(1) {
            let (block, properties) = split(&s.name);
            let half = ["_door", "_bed", "piston_head", "_head", "_banner"].iter().any(|e| block.ends_with(e)) || block.contains("wall_") || matches!(block, "tall_grass" | "large_fern" | "sunflower" | "peony" | "lilac" | "rose_bush" | "tall_seagrass" | "kelp_plant");
            if info[i].fluid || half || s.quads.is_empty() || block.is_empty() {
                continue;
            }
            let score = ["axis=y", "type=bottom", "facing=north", "half=bottom", "shape=straight", "waterlogged=false", "distance=7", "snowy=false", "lit=true"].iter().filter(|p| properties.contains(*p)).count() as i32;
            let e = best.entry(block).or_insert((score, i as u16));
            if score > e.0 {
                *e = (score, i as u16);
            }
        }
        let mut items: Vec<u16> = best.values().map(|b| b.1).collect();
        items.sort_unstable();
        for i in &mut info {
            i.loot = loot(&i.block).and_then(|l| best.get(l).or_else(|| best.get(i.block.as_str()))).map_or(0, |b| b.1);
        }
        let find = |n: &str| ids.get(n).copied();
        let mut water = [0; 9];
        for (i, w) in water.iter_mut().enumerate() {
            let level = if i == 0 { 8 } else { 8 - i };
            *w = find(&format!("water[level={level}]")).unwrap_or(0);
        }
        let named = |n: &str| best.get(n).map_or(0, |b| b.1);
        let (dirt, grass) = (named("dirt"), named("grass_block"));
        Self { info, names: states.iter().map(|s| s.name.clone()).collect(), ids, items, water, dirt, grass }
    }
    pub fn get(&self, id: u16) -> &Info {
        &self.info[id as usize]
    }
    /// The state with this name, properties and all.
    pub fn state(&self, name: &str) -> Option<u16> {
        self.ids.get(name).copied()
    }
    /// The item state of a block called `block`.
    pub fn item(&self, block: &str) -> Option<u16> {
        self.items.iter().copied().find(|&i| self.info[i as usize].block == block)
    }
    /// The state an item becomes when it is put against `face` with the pointer at height `up` (0..1) of the block,
    /// by someone looking along `yaw` (radians): logs lie along the face, stairs and furnaces turn, slabs go up or down.
    pub fn placed(&self, item: u16, name: &str, face: usize, up: f32, yaw: f32) -> u16 {
        let (block, properties) = split(name);
        if properties.is_empty() {
            return item;
        }
        let quarter = (yaw.rem_euclid(std::f32::consts::TAU) / std::f32::consts::FRAC_PI_2).round() as usize % 4;
        let ahead = ["south", "west", "north", "east"];
        // Stairs climb the way one looks; everything else turns its front to whoever puts it down.
        let facing = ahead[if block.ends_with("stairs") { quarter } else { (quarter + 2) % 4 }];
        let high = face == 0 || (face != 1 && up > 0.5);
        let changed: Vec<String> = properties
            .split(',')
            .map(|p| match p.split_once('=') {
                Some(("axis", _)) => format!("axis={}", ["y", "z", "x"][face / 2]),
                Some(("facing", _)) => format!("facing={facing}"),
                Some(("type", _)) => format!("type={}", if high { "top" } else { "bottom" }),
                Some(("half", _)) => format!("half={}", if high { "top" } else { "bottom" }),
                _ => p.into(),
            })
            .collect();
        self.state(&format!("{block}[{}]", changed.join(","))).unwrap_or(item)
    }
}

impl Info {
    fn new(s: &State) -> Self {
        let (block, properties) = split(&s.name);
        let boxes: Vec<[f32; 6]> = s.boxes.iter().map(|b| b.map(|v| v as f32 / 32.0)).collect();
        let mut outline = [1.0f32, 1.0, 1.0, 0.0, 0.0, 0.0];
        let mut grow = |p: [f32; 3]| (0..3).for_each(|i| {
            outline[i] = outline[i].min(p[i].clamp(0.0, 1.0));
            outline[i + 3] = outline[i + 3].max(p[i].clamp(0.0, 1.0));
        });
        boxes.iter().for_each(|b| {
            grow([b[0], b[1], b[2]]);
            grow([b[3], b[4], b[5]]);
        });
        if boxes.is_empty() {
            s.quads.iter().flat_map(|q| q.pos).for_each(|p| grow(p.map(|v| v as f32 / 32.0)));
        }
        let fluid = s.flags & FLUID != 0;
        let level: u8 = properties.split(',').find_map(|p| p.strip_prefix("level=")).and_then(|l| l.parse().ok()).unwrap_or(0);
        let plant = boxes.is_empty() && !fluid;
        let (mut hard, tool, needs_tool, mut material) = hardness(block);
        if plant {
            (hard, material) = (0.0, if block.contains("torch") || block.contains("rail") { Material::Wood } else { Material::Plant });
        }
        let lava = block == "lava";
        let tall = boxes.iter().any(|b| b[4] > 1.0);
        Self {
            block: block.into(),
            hardness: if fluid { -1.0 } else { hard },
            tool: if plant { Tool::None } else { tool },
            needs_tool: needs_tool && !plant,
            material,
            opaque: s.flags & OPAQUE != 0,
            opacity: s.opacity,
            glow: s.glow,
            outline,
            fluid,
            lava,
            amount: if !fluid { 0 } else if level == 0 || level >= 8 { 8 } else { 8 - level },
            falling: fluid && level >= 8,
            gives_way: fluid || matches!(block, "short_grass" | "tall_grass" | "fern" | "snow" | "vine" | "dead_bush"),
            rests: plant && !block.contains("vine") && !block.contains("wall_"),
            drops_down: matches!(block, "sand" | "red_sand" | "gravel") || block.ends_with("concrete_powder"),
            way: if fluid { if lava { Way::Lava } else { Way::Water } } else if tall { Way::Fence } else if boxes.is_empty() { Way::Open } else { Way::Blocked },
            loot: 0,
            boxes,
        }
    }
    /// Whether it holds up a plant or a torch and stops water: a whole block.
    pub fn solid(&self) -> bool {
        self.opaque || self.boxes.iter().any(|b| *b == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0])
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

    fn info(&self, x: i32, y: i32, z: i32) -> Option<&Info> {
        self.block(x, y, z).map(|b| self.blocks().get(b))
    }
}
/// A world that can be changed. Light and meshes follow by themselves.
pub trait Land: World {
    fn set(&mut self, x: i32, y: i32, z: i32, id: u16) -> bool;
    fn world(&self) -> &dyn World;
    /// The full name of a state, properties and all.
    fn name(&self, id: u16) -> String {
        self.blocks().names[id as usize].clone()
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
    fn is_liquid(&self, x: i32, y: i32, z: i32) -> bool {
        self.info(x, y, z).is_some_and(|i| i.fluid)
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
    walk(from, dir, reach, |at| {
        let id = w.block(at[0], at[1], at[2])?;
        if id == 0 || w.blocks().get(id).fluid {
            return None;
        }
        let o = w.blocks().get(id).outline;
        let (distance, axis) = enter(from, dir, std::array::from_fn(|i| o[i] as f64 + at[i % 3] as f64))?;
        if distance > reach {
            return None;
        }
        let face = [[4, 5], [0, 1], [2, 3]][axis][(dir[axis] < 0.0) as usize];
        Some(Hit { at, face, distance, point: std::array::from_fn(|i| from[i] + dir[i] * distance) })
    })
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
    use crate::format::{CUTOUT, TRANSLUCENT};
    use crate::mesh::box_quads;

    fn cube(name: &str) -> State {
        State { name: name.into(), flags: OPAQUE, opacity: 15, boxes: vec![[0, 0, 0, 32, 32, 32]], quads: box_quads([0, 0, 0, 32, 32, 32], [0; 6], [0; 6]), ..Default::default() }
    }
    pub fn states() -> Vec<State> {
        let mut all = vec![State::default(), cube("stone"), cube("dirt"), cube("grass_block"), cube("cobblestone"), cube("sand"), cube("bedrock"), cube("oak_log[axis=x]"), cube("oak_log[axis=y]"), cube("oak_log[axis=z]")];
        all.push(State { name: "torch".into(), flags: CUTOUT, glow: 14, quads: box_quads([14, 0, 14, 18, 20, 18], [0; 6], [0; 6]), ..Default::default() });
        all.push(State { name: "oak_fence".into(), boxes: vec![[12, 0, 12, 20, 48, 20]], quads: box_quads([12, 0, 12, 20, 32, 20], [0; 6], [0; 6]), ..Default::default() });
        all.push(State { name: "oak_slab[type=bottom]".into(), boxes: vec![[0, 0, 0, 32, 16, 32]], quads: box_quads([0, 0, 0, 32, 16, 32], [0; 6], [0; 6]), ..Default::default() });
        for level in 0..9 {
            all.push(State { name: format!("water[level={level}]"), flags: FLUID | TRANSLUCENT, opacity: 1, group: 99, quads: box_quads([0, 0, 0, 32, 32, 32], [0; 6], [0; 6]), ..Default::default() });
        }
        all.push(cube("white_wool"));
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
    fn logs_lie_along_the_face_they_are_put_on() {
        let b = Blocks::new(&states());
        let log = b.item("oak_log").unwrap();
        assert_eq!(log, b.state("oak_log[axis=y]").unwrap());
        assert_eq!(b.placed(log, "oak_log[axis=y]", 5, 0.5, 0.0), b.state("oak_log[axis=x]").unwrap());
        assert_eq!(b.placed(log, "oak_log[axis=y]", 1, 0.5, 0.0), log);
        // No top slab in this world: the bottom one is used.
        let slab = b.item("oak_slab").unwrap();
        assert_eq!(b.placed(slab, "oak_slab[type=bottom]", 0, 0.5, 0.0), slab);
    }
    #[test]
    fn what_mining_gives() {
        let b = Blocks::new(&states());
        let of = |n: &str| b.info[b.get(b.state(n).unwrap()).loot as usize].block.clone();
        assert_eq!((of("stone"), of("grass_block"), of("sand")), ("cobblestone".into(), "dirt".into(), "sand".into()));
    }
}
