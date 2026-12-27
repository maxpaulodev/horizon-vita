//! A world with Minecraft's own land: made by Horizon's generator from the tables `horizon-prepare` computes from the
//! player's game. A part of it is written out here; the console makes the rest as the player gets there.
use crate::java::{Biomes, Blocks, bare, list};
use horizon_core::nbt::{Limits, Tag};
use horizon_vita_core::blocks::{plain, split};
use horizon_vita_core::finish::Finisher;
use horizon_vita_core::format::{Column, Header, S, index};
use horizon_vita_land::{Ground, MIN_SECTION, Maker, SECTIONS, Source, state_name, tables};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

pub struct Options {
    /// What `horizon-prepare --prepare` made.
    pub prepared: PathBuf,
    pub jar: PathBuf,
    pub seed: i64,
    /// Where to start, unless it is where Minecraft would.
    pub center: Option<(i32, i32)>,
    /// Chunks written out each way from the start.
    pub radius: i32,
    /// Where the console's tables go.
    pub tables: PathBuf,
}

/// A chunk's makings by its place, taken through the stages of the generator.
#[derive(Default)]
struct Area {
    grounds: HashMap<(i32, i32), Ground>,
}
impl Area {
    fn furnish(&mut self, m: &mut Maker, x: i32, z: i32) -> Result<(), String> {
        let place = |i: usize| (x + i as i32 % 3 - 1, z + i as i32 / 3 - 1);
        for i in 0..9 {
            if let std::collections::hash_map::Entry::Vacant(e) = self.grounds.entry(place(i)) {
                e.insert(m.ground(place(i).0, place(i).1)?);
            }
        }
        let nine = std::array::from_fn(|i| self.grounds.remove(&place(i)).expect("made just now"));
        for (i, g) in m.furnish(nine).into_iter().enumerate() {
            self.grounds.insert(place(i), g);
        }
        Ok(())
    }
}

/// The states of the game's buildings, whichever way they are turned.
fn built(blocks: &Blocks) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    for name in blocks.jar.names().filter(|n| n.starts_with("data/minecraft/structure/") && n.ends_with(".nbt")) {
        if ["end_city", "bastion", "nether_fossils", "empty"].iter().any(|n| name.contains(n)) {
            continue;
        }
        let read = || {
            let raw = horizon_world::compression::Compression::Gzip.decode(&blocks.jar.read(name).ok()?, Limits::saved().max_bytes).ok()?;
            Some(horizon_core::nbt::read_named(&raw, Limits::saved()).ok()?.0.tag)
        };
        let Some(root) = read() else {
            eprintln!("{name} could not be read");
            continue;
        };
        let palettes = list(root.get("palettes")).iter().flat_map(|p| match p {
            Tag::List(l) => l.as_slice(),
            _ => &[],
        });
        for s in list(root.get("palette")).iter().chain(palettes) {
            let (name, mut p) = crate::java::state_of(s);
            for _ in 0..4 {
                all.insert(written(bare(&name), &p));
                p = turned(&p);
            }
        }
    }
    all
}
fn written(name: &str, p: &BTreeMap<String, String>) -> String {
    let l: Vec<String> = p.iter().map(|(k, v)| format!("{k}={v}")).collect();
    if l.is_empty() { name.into() } else { format!("{name}[{}]", l.join(",")) }
}
/// A quarter turn to the right.
fn turned(p: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let next = |v: &str| match v {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        "west" => "north",
        "x" => "z",
        "z" => "x",
        "north_south" => "east_west",
        "east_west" => "north_south",
        "south_east" => "south_west",
        "south_west" => "north_west",
        "north_west" => "north_east",
        "north_east" => "south_east",
        "ascending_north" => "ascending_east",
        "ascending_east" => "ascending_south",
        "ascending_south" => "ascending_west",
        "ascending_west" => "ascending_north",
        v => return v.to_string(),
    }.to_string();
    p.iter().map(|(k, v)| match k.as_str() {
        "north" | "east" | "south" | "west" => (next(k), v.clone()),
        "rotation" => (k.clone(), v.parse::<u32>().map_or(v.clone(), |r| ((r + 4) % 16).to_string())),
        "orientation" => (k.clone(), v.split('_').map(next).collect::<Vec<_>>().join("_")),
        _ => (k.clone(), next(v)),
    }).collect()
}

pub fn build(o: &Options) -> Result<(Header, Vec<Column>), String> {
    let mut blocks = Blocks::open(&o.jar)?;
    let mut biomes = Biomes::open(&blocks.jar);
    blocks.greens = biomes.greens(&blocks.jar);
    let names: Vec<String> = blocks.jar.names().filter_map(|n| Some(n.strip_prefix("data/minecraft/worldgen/biome/")?.strip_suffix(".json")?.to_string())).collect();
    let tints: tables::Tints = names.iter().map(|n| (format!("minecraft:{n}"), biomes.tint(&blocks.jar, n))).collect();
    // Made from the console's own tables, so that what it adds later fits at the edges.
    tables::make(&o.prepared, &o.tables, &tints)?;
    let source = Source::read(&o.tables)?;
    // The generator before the client's blocks are known, to find out which it uses.
    let none = horizon_vita_core::blocks::Blocks::new(&blocks.states);
    let scout = Arc::new(horizon_vita_land::Land::new(&source, &none, &tints, o.seed)?);
    let mut maker = scout.maker();
    let spawn = o.center.map_or_else(|| scout.spawn(), |c| Ok([c.0, c.1]))?;
    let (cx, cz) = (spawn[0] >> 4, spawn[1] >> 4);
    println!("seed {}: start near {} {}", o.seed, spawn[0], spawn[1]);

    // Written chunks take one more around them for their light, and those another to be furnished from.
    let far = o.radius + 1;
    let mut area = Area::default();
    for z in cz - far - 1..=cz + far + 1 {
        for x in cx - far - 1..=cx + far + 1 {
            area.furnish(&mut maker, x, z)?;
        }
    }
    let mut used: HashSet<u32> = area.grounds.values().flat_map(Ground::states).collect();
    // The rest of the world has more to it: a look at places far apart.
    let mut seen = 0;
    for i in 0..1200i32 {
        let mut one = Area::default();
        // A sunflower's seeds: evenly far from each other.
        let (r, a) = ((i as f32).sqrt() * 24.0, i as f32 * 2.399_963);
        let (x, z) = (cx + (r * a.cos()) as i32, cz + (r * a.sin()) as i32);
        one.furnish(&mut maker, x, z)?;
        let before = used.len();
        used.extend(one.grounds.values().flat_map(Ground::states));
        if used.len() > before {
            seen = i;
        }
    }
    println!("{} block states in the land, the last new one in look {seen}", used.len());
    let mut names: Vec<String> = used.iter().map(|&i| state_name(source.registry, i as usize)).collect();
    names.sort();
    names.extend(built(&blocks));
    let mut known = HashSet::new();
    for name in names {
        let (block, properties) = split(&name);
        if known.insert(plain(&name)) {
            let properties = properties.split(',').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
            blocks.id((format!("minecraft:{block}"), properties))?;
        }
    }
    blocks.more()?;
    blocks.item_shapes()?;
    if !blocks.unknown.is_empty() {
        eprintln!("no model, so not drawn: {}", blocks.unknown.join(", "));
    }

    let ours = horizon_vita_core::blocks::Blocks::new(&blocks.states);
    let land = Arc::new(horizon_vita_land::Land::new(&source, &ours, &tints, o.seed)?);
    if !land.missing.is_empty() {
        println!("{} blocks have no place in this file: {}", land.missing.len(), land.missing.join(", "));
    }
    let maker = land.maker();
    let mut columns = Vec::new();
    for z in cz - far..=cz + far {
        for x in cx - far..=cx + far {
            columns.push(maker.column(&area.grounds.remove(&(x, z)).expect("furnished")));
        }
    }
    drop(area);
    // As the console finishes its own.
    let optics: Vec<(u8, u8)> = blocks.states.iter().map(|s| (s.opacity, s.glow)).collect();
    let (across, mut finisher) = (far as usize * 2 + 1, Finisher::default());
    let inner = |i: &usize| (1..across - 1).contains(&(i % across)) && (1..across - 1).contains(&(i / across));
    let columns: Vec<Column> = (0..columns.len()).filter(inner).map(|i| finisher.finish(std::array::from_fn(|n| &columns[i + n % 3 + n / 3 * across - across - 1]), &optics)).collect();

    let start = stand(&columns, &blocks, spawn).ok_or("nowhere to stand near the start")?;
    let (atlas, atlas_size) = blocks.atlas.image()?;
    let size = o.radius as u32 * 2 + 1;
    let header = Header {
        min_section: MIN_SECTION,
        sections: SECTIONS as u32,
        min_x: cx - o.radius,
        min_z: cz - o.radius,
        size_x: size,
        size_z: size,
        spawn: start,
        atlas_size,
        atlas,
        states: blocks.states,
        seed: Some(o.seed),
        greens: blocks.greens,
        ..Default::default()
    };
    Ok((header, columns))
}

/// The nearest dry ground under open sky.
fn stand(columns: &[Column], blocks: &Blocks, near: [i32; 2]) -> Option<[f32; 3]> {
    let at: HashMap<(i32, i32), &Column> = columns.iter().map(|c| ((c.x, c.z), c)).collect();
    let mut places: Vec<[i32; 2]> = (-64..=64).flat_map(|z| (-64..=64).map(move |x| [near[0] + x, near[1] + z])).collect();
    places.sort_by_key(|p| (p[0] - near[0]).pow(2) + (p[1] - near[1]).pow(2));
    places.into_iter().find_map(|[x, z]| {
        let c = at.get(&(x >> 4, z >> 4))?;
        let block = |y: usize| c.sections[y / S].as_ref().map_or(0, |s| s.blocks[index((x & 15) as usize, y % S, (z & 15) as usize)]);
        let top = (0..SECTIONS * S).rev().find(|&y| block(y) != 0)?;
        let name = split(&blocks.states[block(top) as usize].name).0;
        matches!(name, "grass_block" | "sand" | "red_sand" | "podzol" | "mycelium" | "snow_block" | "stone" | "coarse_dirt" | "gravel" | "terracotta").then(|| [x as f32 + 0.5, (top as i32 + MIN_SECTION * 16 + 1) as f32, z as f32 + 0.5])
    })
}
