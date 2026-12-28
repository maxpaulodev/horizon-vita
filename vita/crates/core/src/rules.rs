//! The game's own rules for blocks, as Horizon's `horizon_world::level` has them: how they are put down, joined, used,
//! fed with signals, grown and washed away. This is what stands between them and this client's world.
use crate::blocks::Land;
use crate::items;
use crate::mobs::{Class, Mob};
use crate::sim::{Falls, falls};
use crate::window::Store;
use horizon_core::geometry::{Aabb, Direction};
use horizon_core::position::{BlockPos, ChunkPos};
use horizon_core::random::LegacyRandom;
use horizon_world::level::{Behaviours, BlockEntityNeighbors, EntityQuery, LevelAccess, LevelEvent, Precipitation, PrecipitationKind};
use horizon_world::registry::{BlockRegistry, BlockStateId};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

/// The names of the two files they travel in, beside the tables new land is made from.
pub const FILES: [&str; 2] = ["states.bin", "rules.bin"];

pub struct Rules {
    pub registry: &'static BlockRegistry,
    pub blocks: Behaviours,
}
impl Rules {
    pub fn read(folder: &Path) -> io::Result<Self> {
        let registry: &'static BlockRegistry = Box::leak(Box::new(Behaviours::travelled_registry(&std::fs::read(folder.join(FILES[0]))?)?));
        let blocks = Behaviours::travelled(registry, &std::fs::read(folder.join(FILES[1]))?)?;
        Ok(Self { registry, blocks })
    }
    /// The block of a state by the game's full name.
    pub fn name(&self, id: u16) -> &str {
        self.registry.state(BlockStateId(id as u32)).map_or("minecraft:air", |s| &s.name)
    }
}

pub fn at(p: [i32; 3]) -> BlockPos {
    BlockPos::new(p[0], p[1], p[2])
}
pub fn here(p: BlockPos) -> [i32; 3] {
    [p.x, p.y, p.z]
}
/// A side by its place in [`crate::DIRS`], which is the game's own order.
pub fn side(d: usize) -> Direction {
    Direction::ALL[d % 6]
}

/// How far around the player things happen by themselves, in columns.
pub const AWAKE: i32 = 6;

/// This client's world for the length of one call.
pub struct Level<'a> {
    pub land: &'a mut dyn Land,
    pub dice: &'a mut LegacyRandom,
    pub stores: &'a mut BTreeMap<[i32; 3], Store>,
    pub mobs: &'a [Mob],
    /// The player's box, unless nobody is there to be in the way.
    pub me: Option<[f64; 6]>,
    /// Things lying about, for plates and wires.
    pub lying: &'a [crate::sim::Drop],
    pub arrows: &'a [crate::sim::Arrow],
    pub fittings: &'a BTreeMap<[i32; 3], crate::sim::Fitting>,
    pub carts: &'a [crate::sim::Craft],
    /// The column the player is in.
    pub middle: (i32, i32),
    pub time: i64,
    /// What night and weather take from the sky's light.
    pub dark: i32,
    pub sun: f32,
    pub raining: bool,
    pub thundering: bool,
    pub seed: i64,
    pub events: Vec<LevelEvent>,
    /// Places that changed, with what was there and what is.
    pub changed: Vec<([i32; 3], u16, u16)>,
    /// What containers held that are gone.
    pub spilled: Vec<([i32; 3], Store)>,
}
impl Level<'_> {
    fn bodies(&self, which: EntityQuery) -> impl Iterator<Item = [f64; 6]> + '_ {
        let living = matches!(which, EntityQuery::Everything | EntityQuery::Mobs);
        let small = |p: [f64; 3], r: f64, h: f64| [p[0] - r, p[1], p[2] - r, p[0] + r, p[1] + h, p[2] + r];
        let mobs = self.mobs.iter().filter(move |m| living && m.alive() && m.kind().class != Class::Ambient).map(|m| m.bounds(0.0));
        let things = self.lying.iter().filter(move |_| which == EntityQuery::Everything).map(move |d| small(d.at, 0.125, 0.25));
        let arrows = self.arrows.iter().filter(move |_| matches!(which, EntityQuery::Everything | EntityQuery::Arrows)).map(move |a| small(a.at, 0.25, 0.5));
        let carts = self.carts.iter().filter(move |c| match which {
            EntityQuery::Everything => true,
            EntityQuery::Minecart => c.make() == crate::sim::Make::Cart,
            _ => false,
        }).map(|c| c.bounds(0.0));
        self.me.into_iter().filter(move |_| living).chain(mobs).chain(things).chain(arrows).chain(carts)
    }
}
fn meet(a: &[f64; 6], b: &[f64; 6]) -> bool {
    (0..3).all(|i| a[i] < b[i + 3] - 1e-7 && a[i + 3] > b[i] + 1e-7)
}

impl BlockEntityNeighbors for Level<'_> {}
impl LevelAccess for Level<'_> {
    fn block_state(&self, p: BlockPos) -> BlockStateId {
        BlockStateId(self.land.block(p.x, p.y, p.z).unwrap_or(0) as u32)
    }
    fn set_raw(&mut self, p: BlockPos, state: BlockStateId) -> Option<BlockStateId> {
        let old = self.land.block(p.x, p.y, p.z)?;
        let new = u16::try_from(state.0).ok()?;
        if old != new {
            if !self.land.set(p.x, p.y, p.z, new) {
                return None;
            }
            self.changed.push((here(p), old, new));
        }
        Some(BlockStateId(old as u32))
    }
    fn is_loaded(&self, p: BlockPos) -> bool {
        self.land.block(p.x, 0, p.z).is_some()
    }
    fn min_y(&self) -> i32 {
        self.land.heights().0
    }
    fn max_y(&self) -> i32 {
        self.land.heights().1
    }
    fn random(&mut self) -> &mut LegacyRandom {
        self.dice
    }
    fn game_time(&self) -> i64 {
        self.time
    }
    fn block_light(&self, p: BlockPos) -> i32 {
        self.land.light(p.x, p.y, p.z).1 as i32
    }
    fn sky_light(&self, p: BlockPos) -> i32 {
        self.land.light(p.x, p.y, p.z).0 as i32
    }
    fn sky_darken(&self) -> i32 {
        self.dark
    }
    fn sun_angle(&self, _: BlockPos) -> f32 {
        self.sun * 360.0
    }
    fn is_raining(&self) -> bool {
        self.raining
    }
    fn is_thundering(&self) -> bool {
        self.thundering
    }
    fn is_raining_at(&self, p: BlockPos) -> bool {
        self.raining && self.land.light(p.x, p.y, p.z).0 == 15 && falls(self.land.grass(p.x, p.z)) == Falls::Rain
    }
    fn world_seed(&self) -> i64 {
        self.seed
    }
    fn biome_name(&self, p: BlockPos) -> Option<&str> {
        crate::format::biome_name(self.land.biome(here(p)))
    }
    fn should_tick_blocks_at(&self, c: ChunkPos) -> bool {
        (c.x - self.middle.0).abs().max((c.z - self.middle.1).abs()) <= AWAKE
    }
    fn is_ticking_chunk(&self, c: ChunkPos) -> bool {
        // Blocks react to those beside them: the columns around have to be there too.
        self.should_tick_blocks_at(c) && (-1..=1).all(|z| (-1..=1).all(|x| self.land.block((c.x + x) * 16, 0, (c.z + z) * 16).is_some()))
    }
    fn is_unobstructed(&self, p: BlockPos, state: BlockStateId) -> bool {
        let boxes = &self.land.blocks().get(state.0 as u16).boxes;
        let corner = [p.x as f64, p.y as f64, p.z as f64];
        let mut placed = boxes.iter().map(|b| -> [f64; 6] { std::array::from_fn(|i| b[i] as f64 + corner[i % 3]) });
        placed.all(|b| !self.bodies(EntityQuery::Mobs).any(|m| meet(&m, &b)))
    }
    fn count_entities(&self, area: Aabb, which: EntityQuery) -> usize {
        let (a, b) = (area.min_position(), area.max_position());
        let area = [a.x, a.y, a.z, b.x, b.y, b.z];
        self.bodies(which).filter(|m| meet(m, &area)).count()
    }
    /// `AbstractContainerMenu.getRedstoneSignalFromContainer`.
    fn block_entity_analog_signal(&mut self, p: BlockPos, state: BlockStateId, _: Direction) -> i32 {
        if let Some(n) = crate::sim::reading_of(self.fittings.get(&here(p)), self.land.blocks().get(state.0 as u16).block) {
            return n;
        }
        let Some(s) = self.stores.get(&here(p)) else { return 0 };
        let full: f32 = s.items.iter().filter(|i| !i.empty()).map(|i| i.count as f32 / items::most(i.item) as f32).sum();
        (full / s.items.len().max(1) as f32 * 14.0).floor() as i32 + (full > 0.0) as i32
    }
    fn block_entity_is_container(&self, p: BlockPos) -> bool {
        self.stores.contains_key(&here(p))
    }
    // A chest keeps its things when only its shape changes: the library asks only where the block is another.
    fn remove_block_entity(&mut self, p: BlockPos, _: BlockStateId, _: bool) -> u8 {
        if let Some(s) = self.stores.remove(&here(p)) {
            self.spilled.push((here(p), s));
        }
        0
    }
    /// What `ServerLevel.tickPrecipitation` asks of the place a drop falls on.
    fn precipitation(&self, p: BlockPos) -> Option<Precipitation> {
        let (floor, _) = self.min_max();
        let top = (floor..self.land.top(p.x, p.z)?).rev().find(|&y| self.land.info(p.x, y, p.z).is_some_and(|i| i.fluid || !i.boxes.is_empty()))? + 1;
        let kind = match (self.raining, falls(self.land.grass(p.x, p.z))) {
            (_, Falls::Nothing) => PrecipitationKind::None,
            (_, Falls::Rain) => PrecipitationKind::Rain,
            (_, Falls::Snow) => PrecipitationKind::Snow,
        };
        let cold = kind == PrecipitationKind::Snow;
        let dim = |y: i32| self.land.light(p.x, y, p.z).1 < 10;
        let water = |x: i32, z: i32| self.land.info(x, top - 1, z).is_some_and(|i| i.fluid && !i.lava && i.amount == 8);
        let edge = || [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| !water(p.x + d.0, p.z + d.1));
        Some(Precipitation {
            top: BlockPos::new(p.x, top, p.z),
            freezes_below: cold && dim(top - 1) && water(p.x, p.z) && !self.land.info(p.x, top - 1, p.z)?.wet && edge(),
            snows_at_top: cold && dim(top) && self.land.info(p.x, top, p.z).is_some_and(|i| i.block.is_empty() || i.block == "snow"),
            kind,
        })
    }
    fn emit(&mut self, event: LevelEvent) {
        self.events.push(event);
    }
}
impl Level<'_> {
    fn min_max(&self) -> (i32, i32) {
        self.land.heights()
    }
}
