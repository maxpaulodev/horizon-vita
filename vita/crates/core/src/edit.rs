//! Changes a block and mends the light around it, as far as light reaches: at most the eight columns around.
use crate::DIRS;
use crate::blocks::Blocks;
use crate::format::{Column, S, Section, index};
use std::collections::VecDeque;
use std::sync::Arc;

/// The column of a change and its neighbours, z first then x, taken out of the world while it is worked on.
pub struct Area {
    pub columns: [Option<Arc<Column>>; 9],
    /// The middle column.
    pub at: (i32, i32),
    /// The world's lowest block and how many there are.
    pub floor: i32,
    pub height: i32,
    /// Sections to mesh again, a bit each.
    pub stale: [u64; 9],
    /// Those of them whose shape changed, not only their light.
    pub shaped: [u64; 9],
    /// Columns whose contents changed.
    pub changed: [bool; 9],
}

/// A place whose light is to be mended, more than once if it changed more than once: whether it lets less through than before, and whether it shines less.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dim {
    pub at: [i32; 3],
    denser: bool,
    duller: bool,
}

impl Area {
    pub fn new(columns: [Option<Arc<Column>>; 9], at: (i32, i32), floor: i32, height: i32) -> Self {
        Self { columns, at, floor, height, stale: [0; 9], shaped: [0; 9], changed: [false; 9] }
    }
    fn slot(&self, x: i32, z: i32) -> Option<usize> {
        let (dx, dz) = ((x >> 4) - self.at.0 + 1, (z >> 4) - self.at.1 + 1);
        ((0..3).contains(&dx) && (0..3).contains(&dz)).then(|| (dz * 3 + dx) as usize)
    }
    /// The block and its light; `None` outside. A section that is not there is lit air.
    fn get(&self, x: i32, y: i32, z: i32) -> Option<(u16, u8)> {
        let y = y - self.floor;
        if !(0..self.height).contains(&y) {
            return None;
        }
        let c = self.columns[self.slot(x, z)?].as_ref()?;
        Some(c.sections[y as usize / S].as_ref().map_or((0, 0xf0), |s| {
            let i = index((x & 15) as usize, y as usize % S, (z & 15) as usize);
            (s.blocks[i], s.light[i])
        }))
    }
    fn with(&mut self, x: i32, y: i32, z: i32, f: impl FnOnce(&mut Section, usize)) {
        let Some(slot) = self.slot(x, z) else { return };
        let Some(c) = &mut self.columns[slot] else { return };
        let up = (y - self.floor) as usize;
        let s = Arc::make_mut(c).sections[up / S].get_or_insert_with(|| Section::new(15));
        f(s, index((x & 15) as usize, up % S, (z & 15) as usize));
        self.changed[slot] = true;
        // Faces take their light from the cells in front of them, corners from the ones beside those.
        let near = |v: i32| (if v & 15 == 0 { -1 } else { 0 }, if v & 15 == 15 { 1 } else { 0 });
        let ((x0, x1), (y0, y1), (z0, z1)) = (near(x), near(y - self.floor), near(z));
        for dz in z0..=z1 {
            for dx in x0..=x1 {
                let Some(n) = self.slot(x + dx, z + dz) else { continue };
                for dy in y0..=y1 {
                    let section = (up as i32 + dy) >> 4;
                    if (0..self.height >> 4).contains(&section) {
                        self.stale[n] |= 1 << section;
                    }
                }
            }
        }
    }

    /// Sets a block and leaves the light as it was. `None` where nothing changed, else how the light has to: see
    /// [`Dim`].
    pub fn set(&mut self, blocks: &Blocks, x: i32, y: i32, z: i32, id: u16) -> Option<Option<Dim>> {
        let (old, _) = self.get(x, y, z)?;
        if old == id {
            return None;
        }
        self.with(x, y, z, |s, i| s.blocks[i] = id);
        self.shaped = self.stale;
        if blocks.lives[id as usize]
            && let Some(c) = self.slot(x, z).and_then(|s| self.columns[s].as_mut())
        {
            Arc::make_mut(c).lively |= 1 << ((y - self.floor) as usize / S);
        }
        let (a, b) = (blocks.get(old), blocks.get(id));
        Some(((a.opacity, a.glow) != (b.opacity, b.glow)).then(|| Dim { at: [x, y, z], denser: b.opacity > a.opacity, duller: b.glow < a.glow }))
    }

    /// Mends the light after many changes at once, as `LightEngine.runLightUpdates` does: first takes away all that
    /// came through the cells that got darker, then lets what is left flow back.
    pub fn relight(&mut self, blocks: &Blocks, all: &[Dim]) {
        for shift in [4, 0] {
            self.flow(blocks, all, shift);
        }
    }
    fn flow(&mut self, blocks: &Blocks, all: &[Dim], shift: u8) {
        let sky = shift == 4;
        let put = |area: &mut Self, p: [i32; 3], l: u8| area.with(p[0], p[1], p[2], |s, i| s.light[i] = s.light[i] & !(15 << shift) | l << shift);
        let (mut gone, mut flow) = (VecDeque::new(), VecDeque::new());
        for d in all {
            let at = d.at;
            let Some((id, light)) = self.get(at[0], at[1], at[2]) else { continue };
            let (have, glow) = (light >> shift & 15, if sky { 0 } else { blocks.get(id).glow });
            if glow < have && (d.denser || !sky && d.duller) {
                put(self, at, 0);
                gone.push_back((at, have));
            } else {
                // Nothing gets darker for this: what is around it may shine into it now.
                for (d, dir) in DIRS.iter().enumerate() {
                    let n = [at[0] + dir[0], at[1] + dir[1], at[2] + dir[2]];
                    match self.get(n[0], n[1], n[2]) {
                        Some((_, light)) if light >> shift & 15 > 1 => flow.push_back((n, light >> shift & 15)),
                        // Above the world is open sky.
                        None if sky && d == 1 && n[1] >= self.floor + self.height => flow.push_back((n, 15)),
                        _ => {}
                    }
                }
            }
        }
        while let Some((p, l)) = gone.pop_front() {
            for (d, dir) in DIRS.iter().enumerate() {
                let n = [p[0] + dir[0], p[1] + dir[1], p[2] + dir[2]];
                let Some((id, light)) = self.get(n[0], n[1], n[2]) else {
                    if sky && d == 1 && n[1] >= self.floor + self.height {
                        flow.push_back((n, 15));
                    }
                    continue;
                };
                let have = light >> shift & 15;
                if have == 0 {
                    continue;
                }
                if have < l || (sky && d == 0 && l == 15 && have == 15) {
                    put(self, n, 0);
                    gone.push_back((n, have));
                    let glow = blocks.get(id).glow;
                    if !sky && glow > 0 {
                        put(self, n, glow);
                        flow.push_back((n, glow));
                    }
                } else {
                    flow.push_back((n, have));
                }
            }
        }
        for d in all.iter().filter(|_| !sky) {
            let Some((id, light)) = self.get(d.at[0], d.at[1], d.at[2]) else { continue };
            let glow = blocks.get(id).glow;
            if glow > 0 && glow >= light & 15 {
                put(self, d.at, glow);
                flow.push_back((d.at, glow));
            }
        }
        while let Some((p, l)) = flow.pop_front() {
            // Overtaken by a later removal or a brighter light.
            if self.get(p[0], p[1], p[2]).is_some_and(|c| c.1 >> shift & 15 != l) {
                continue;
            }
            for (d, dir) in DIRS.iter().enumerate() {
                let n = [p[0] + dir[0], p[1] + dir[1], p[2] + dir[2]];
                let Some((id, light)) = self.get(n[0], n[1], n[2]) else { continue };
                let next = spread(l, blocks.get(id).opacity, sky && d == 0);
                if next > light >> shift & 15 {
                    put(self, n, next);
                    flow.push_back((n, next));
                }
            }
        }
    }
}

/// The light a block gets from a neighbour: full sky light falls through clear blocks undimmed.
pub fn spread(from: u8, opacity: u8, falling: bool) -> u8 {
    if falling && from == 15 && opacity == 0 { 15 } else { from.saturating_sub(opacity.max(1)) }
}

/// Lights whole columns from nothing: for worlds that come without light.
pub fn light(columns: &mut [Column], optics: &[(u8, u8)]) {
    let at: std::collections::HashMap<(i32, i32), usize> = columns.iter().enumerate().map(|(i, c)| ((c.x, c.z), i)).collect();
    let sections = columns.first().map_or(0, |c| c.sections.len());
    let top = (sections * S) as i32;
    // Every section up to a column's highest gets light of its own, and one more for what shines out of it.
    for c in columns.iter_mut() {
        let high = c.sections.iter().rposition(Option::is_some).map_or(0, |h| (h + 2).min(sections));
        for s in &mut c.sections[..high] {
            s.get_or_insert_with(|| Section::new(0)).light.fill(0);
        }
    }
    for shift in [4u8, 0] {
        let mut queue: VecDeque<(i32, i32, i32, u8)> = VecDeque::new();
        for c in columns.iter_mut() {
            for z in 0..S {
                for x in 0..S {
                    let mut sky = 15u8;
                    for y in (0..top).rev() {
                        let Some(s) = &mut c.sections[y as usize / S] else { continue };
                        let i = index(x, y as usize % S, z);
                        let (opacity, glow) = optics[s.blocks[i] as usize];
                        let l = if shift == 4 {
                            sky = spread(sky, opacity, true);
                            sky
                        } else {
                            glow
                        };
                        if l > 0 {
                            s.light[i] |= l << shift;
                            queue.push_back((c.x * 16 + x as i32, y, c.z * 16 + z as i32, l));
                        }
                    }
                }
            }
        }
        while let Some((x, y, z, l)) = queue.pop_front() {
            for (d, dir) in DIRS.iter().enumerate() {
                let (nx, ny, nz) = (x + dir[0], y + dir[1], z + dir[2]);
                if !(0..top).contains(&ny) {
                    continue;
                }
                let Some(&c) = at.get(&(nx >> 4, nz >> 4)) else { continue };
                let Some(s) = &mut columns[c].sections[ny as usize / S] else { continue };
                let i = index((nx & 15) as usize, ny as usize % S, (nz & 15) as usize);
                let n = spread(l, optics[s.blocks[i] as usize].0, shift == 4 && d == 0);
                if n > s.light[i] >> shift & 15 {
                    s.light[i] = s.light[i] & !(15 << shift) | n << shift;
                    if n > 1 {
                        queue.push_back((nx, ny, nz, n));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_roof_casts_a_shadow_that_light_creeps_under() {
        let mut s = Section::new(0);
        for i in 0..256 {
            s.blocks[index(i % 16, 8, i / 16)] = 1;
        }
        let mut c = vec![Column { x: 0, z: 0, sections: vec![Some(s), None], tints: [[[0; 3]; 3]; 16], ..Default::default() }];
        c[0].sections[0].as_mut().unwrap().blocks[index(0, 8, 0)] = 0;
        c[0].sections[0].as_mut().unwrap().blocks[index(15, 2, 15)] = 2;
        light(&mut c, &[(0, 0), (15, 0), (15, 14)]);
        let l = |x, y, z| c[0].sections[0].as_ref().unwrap().light[index(x, y, z)];
        assert_eq!((l(5, 9, 5) >> 4, l(0, 7, 0) >> 4, l(3, 7, 0) >> 4, l(5, 8, 5)), (15, 15, 12, 0));
        assert_eq!((l(14, 2, 15) & 15, l(13, 2, 15) & 15), (13, 12));
    }
    /// Hundreds of random changes, each mended in place, must leave the light a whole new lighting gives.
    #[test]
    fn mended_light_is_the_same_as_new_light() {
        let states = crate::blocks::tests::states();
        let blocks = Blocks::new(&states);
        let optics: Vec<(u8, u8)> = states.iter().map(|s| (s.opacity, s.glow)).collect();
        let id = |n: &str| blocks.state(n).unwrap();
        let kinds = [0, 0, id("lava[level=0]"), id("stone"), id("stone"), id("torch"), id("water[level=0]"), id("oak_fence")];
        let mut columns: Vec<Column> = (0..9).map(|i| Column { x: i % 3 - 1, z: i / 3 - 1, sections: vec![Some(Section::new(0)), Some(Section::new(0)), None], tints: [[[0; 3]; 3]; 16], ..Default::default() }).collect();
        for c in &mut columns {
            c.sections[0].as_mut().unwrap().blocks.fill(id("stone"));
        }
        light(&mut columns, &optics);
        let mut area = Area::new(std::array::from_fn(|i| Some(Arc::new(columns[i].clone()))), (0, 0), -16, 48);
        let mut seed = 7u32;
        let mut random = |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) % n
        };
        let mut dim: Vec<Dim> = Vec::new();
        for i in 0..600 {
            let p = [random(16) as i32, random(26) as i32 - 9, random(16) as i32];
            if let Some(Some(d)) = area.set(&blocks, p[0], p[1], p[2], kinds[random(8) as usize]) {
                dim.push(d);
            }
            // One at a time, and many together.
            if i % 120 < 60 || i % 20 == 19 {
                area.relight(&blocks, &std::mem::take(&mut dim));
            }
            if i % 60 != 59 {
                continue;
            }
            let mended: Vec<Column> = area.columns.iter().flatten().map(|c| (**c).clone()).collect();
            let mut fresh = mended.clone();
            light(&mut fresh, &optics);
            for (a, b) in mended.iter().zip(&fresh) {
                for (y, (a, b)) in a.sections.iter().zip(&b.sections).enumerate() {
                    let (Some(a), Some(b)) = (a, b) else { continue };
                    let wrong = a.light.iter().zip(b.light.iter()).position(|(a, b)| a != b);
                    assert_eq!(wrong, None, "after {i} changes, section {y}");
                }
            }
        }
    }
    #[test]
    fn a_change_on_an_edge_stales_the_sections_it_touches() {
        let blocks = Blocks::new(&crate::blocks::tests::states());
        let column = |i: i32| Some(Arc::new(Column { x: i % 3, z: i / 3, sections: vec![Some(Section::new(15)); 2], tints: [[[0; 3]; 3]; 16], ..Default::default() }));
        let mut a = Area::new(std::array::from_fn(|i| column(i as i32)), (1, 1), 0, 32);
        // Same light in and out, so that only the block itself counts.
        assert!(a.set(&blocks, 16, 15, 20, blocks.state("oak_fence").unwrap()).is_some());
        assert_eq!(a.stale, [0, 0, 0, 3, 3, 0, 0, 0, 0]);
        assert_eq!(a.changed.iter().filter(|c| **c).count(), 1);
        assert!(a.set(&blocks, 16, 200, 20, 1).is_none());
    }
}
