//! What a chunk gets beyond its bare ground: ores, trees and buildings, which reach into the chunks around it. In the
//! game each chunk finds what those before it left there, so that a forest depends on the way one came. Here every
//! chunk does its work on bare ground all around, and a finished chunk is its own ground with the works of nine laid on
//! it in one order: the same seed is the same land, however often a part of it is made and let go again.
use crate::{Ground, Maker};
use horizon_core::nbt::Compound;
use horizon_world::registry::BlockStateId;

const NONE: BlockStateId = BlockStateId(0);

/// One block that somebody's work changes: where in the chunk, what was there, and what comes there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Put {
    /// Height above the bottom, then z, then x, as sections number their blocks.
    at: u32,
    old: u16,
    new: u16,
}
/// The part of a chunk's work that lies in one of the nine.
#[derive(Clone, Default)]
struct Part {
    puts: Vec<Put>,
    chests: Vec<([i32; 3], Compound)>,
    dwellers: Vec<Compound>,
}
/// What furnishing a chunk does to it and to those around, z first.
pub struct Works([Part; 9]);

/// What gives way to what where two chunks want the same block.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Firm {
    /// Grass, flowers, snow, vines: whatever a tree grows over.
    Slight,
    Leaves,
    Solid,
}
impl Firm {
    pub(crate) fn of(block: &str) -> Self {
        const SLIGHT: [&str; 26] = [
            "air", "cave_air", "water", "snow", "vine", "short_grass", "tall_grass", "fern", "large_fern", "bush", "firefly_bush", "leaf_litter", "dead_bush", "short_dry_grass", "tall_dry_grass", "seagrass", "tall_seagrass", "kelp", "kelp_plant",
            "glow_lichen", "pink_petals", "wildflowers", "moss_carpet", "pale_moss_carpet", "hanging_roots", "pale_hanging_moss",
        ];
        const FLOWERS: [&str; 18] = [
            "dandelion", "poppy", "blue_orchid", "allium", "azure_bluet", "red_tulip", "orange_tulip", "white_tulip", "pink_tulip", "oxeye_daisy", "cornflower", "lily_of_the_valley", "sunflower", "lilac", "rose_bush", "peony", "brown_mushroom", "red_mushroom",
        ];
        if SLIGHT.contains(&block) || FLOWERS.contains(&block) {
            Firm::Slight
        } else if block.ends_with("_leaves") {
            Firm::Leaves
        } else {
            Firm::Solid
        }
    }
}

impl Maker {
    /// Ores, trees, plants and buildings for the middle of nine chunks of bare ground.
    pub fn work(&mut self, nine: [&Ground; 9]) -> Works {
        let mut done = nine.map(|g| g.0.clone());
        // What one chunk cannot have is no reason to go without the rest.
        let _ = self.worker.decorate(&mut done);
        let (mut was, mut is) = (Box::new([0u32; 4096]), Box::new([0u32; 4096]));
        Works(std::array::from_fn(|i| {
            let (old, new) = (&nine[i].0, &done[i]);
            let mut puts = Vec::new();
            let (low, high) = (new.terrain.min_y(), new.terrain.min_y() + new.terrain.height());
            for y in (low..high).step_by(16) {
                let there = [new.terrain.section_states(y, &mut is), old.terrain.section_states(y, &mut was)];
                if there == [false; 2] || *is == *was {
                    continue;
                }
                for (j, (new, old)) in is.iter().zip(was.iter()).enumerate().filter(|(_, (a, b))| a != b) {
                    puts.push(Put { at: ((y - low) as u32) << 8 | j as u32, old: *old as u16, new: *new as u16 });
                }
            }
            puts.shrink_to_fit();
            Part { puts, chests: new.block_entities[old.block_entities.len()..].to_vec(), dwellers: new.entities[old.entities.len()..].to_vec() }
        }))
    }
    /// A chunk's ground with its own work, `works[4]`, and that of those around it.
    pub fn finish(&self, ground: &Ground, works: [&Works; 9]) -> Ground {
        let mut g = ground.0.clone();
        let (low, at) = (g.terrain.min_y(), g.position());
        // Its own first, then the others': where two trees meet, the one that stands here keeps its leaves.
        for i in [4, 0, 1, 2, 3, 5, 6, 7, 8] {
            // The middle of the nine lies on the other side of what is this one's place among them.
            let part = &works[i].0[8 - i];
            let mut lost = Vec::new();
            for p in &part.puts {
                let [x, y, z] = [at.x * 16 + (p.at & 15) as i32, low + (p.at >> 8) as i32, at.z * 16 + (p.at >> 4 & 15) as i32];
                let here = g.terrain.block(x, y, z);
                let new = BlockStateId(p.new as u32);
                if here.0 != p.old as u32 && here != new && self.land.firm[here.0 as usize] >= self.land.firm[p.new as usize] {
                    lost.push([x, y, z]);
                    continue;
                }
                let _ = g.terrain.set_block_worldgen(x, y, z, new);
            }
            g.block_entities.extend(part.chests.iter().filter(|c| !lost.contains(&c.0)).cloned());
            g.entities.extend(part.dwellers.iter().cloned());
        }
        debug_assert_ne!(g.terrain.block(at.x * 16, low, at.z * 16), NONE);
        Ground(g)
    }
}
impl Works {
    pub fn bytes(&self) -> usize {
        self.0.iter().map(|p| p.puts.capacity() * size_of::<Put>()).sum::<usize>() + size_of::<Self>()
    }
}
