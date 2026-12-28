//! The last step for a new column: light, and greens that run into each other, both of which its neighbours have a
//! part in. Light reaches fifteen blocks, so a column and the eight around it are all there is to look at.
use crate::edit::spread;
use crate::format::{Column, S, Section, Tint};

/// Blocks along the edge of the nine columns.
const W: usize = 3 * S;

/// Kept from one column to the next, as it is large.
#[derive(Default)]
pub struct Finisher {
    /// What each block takes from light (high four bits) and gives.
    optics: Vec<u8>,
    light: [Vec<u8>; 2],
    /// Cells that still shine on others, by how brightly.
    waiting: [Vec<u32>; 16],
}

impl Finisher {
    /// Lights the middle one of nine columns, z first then x, and softens its greens. `optics` are each state's.
    pub fn finish(&mut self, nine: [&Column; 9], optics: &[(u8, u8)]) -> Column {
        let middle = nine[4];
        let high = nine.iter().filter_map(|c| c.sections.iter().rposition(Option::is_some)).max().map_or(0, |h| (h + 2).min(middle.sections.len()));
        let cells = high * S * W * W;
        self.optics.clear();
        self.optics.resize(cells, 0);
        for l in &mut self.light {
            l.clear();
            l.resize(cells, 0);
        }
        for (i, c) in nine.iter().enumerate() {
            let corner = i / 3 * S * W + i % 3 * S;
            for (sy, s) in c.sections[..high].iter().enumerate() {
                let Some(s) = s else { continue };
                for (row, blocks) in s.blocks.as_chunks::<S>().0.iter().enumerate() {
                    let start = (sy * S + row / S) * W * W + corner + row % S * W;
                    for (x, (o, &b)) in self.optics[start..start + S].iter_mut().zip(blocks).enumerate() {
                        let (opacity, glow) = optics[b as usize];
                        *o = opacity << 4 | glow;
                        if glow > 0 {
                            self.light[1][start + x] = glow;
                            self.waiting[glow as usize].push((start + x) as u32);
                        }
                    }
                }
            }
        }
        self.flood(1, high * S);
        self.sky(high * S);
        self.flood(0, high * S);

        let mut c = Column { x: middle.x, z: middle.z, sections: Vec::with_capacity(middle.sections.len()), tints: greens(&nine), loot: middle.loot.clone(), biomes: middle.biomes.clone(), dwellers: middle.dwellers.clone(), built: middle.built.clone(), lively: middle.lively };
        for (sy, s) in middle.sections.iter().enumerate() {
            if sy >= high {
                c.sections.push(None);
                continue;
            }
            let mut light = [0u8; S * S * S];
            for (row, out) in light.as_chunks_mut::<S>().0.iter_mut().enumerate() {
                let start = (sy * S + row / S) * W * W + (S + row % S) * W + S;
                let (sky, glow) = (&self.light[0][start..start + S], &self.light[1][start..start + S]);
                out.iter_mut().zip(sky.iter().zip(glow)).for_each(|(o, (s, g))| *o = s << 4 | g);
            }
            // Air in full light need not be kept.
            c.sections.push((s.is_some() || light.iter().any(|&l| l != 0xf0)).then(|| {
                let mut s = Section { blocks: s.as_ref().map_or_else(|| Section::new(0).blocks, |s| s.blocks.clone()), light: crate::format::Apart::new(light) };
                s.share();
                s
            }));
        }
        c
    }

    /// Lets the sky's light fall, and notes from where it spreads sideways.
    fn sky(&mut self, height: usize) {
        // Each place's lowest block in full light.
        let mut open = [0usize; W * W];
        for (i, open) in open.iter_mut().enumerate() {
            let mut sky = 15;
            *open = height;
            for y in (0..height).rev() {
                let at = y * W * W + i;
                sky = spread(sky, self.optics[at] >> 4, true);
                if sky == 0 {
                    break;
                }
                self.light[0][at] = sky;
                if sky == 15 {
                    *open = y;
                } else if sky > 1 {
                    self.waiting[sky as usize].push(at as u32);
                }
            }
        }
        for z in 0..W {
            for x in 0..W {
                let i = z * W + x;
                let near = [(x > 0, i.wrapping_sub(1)), (x + 1 < W, i + 1), (z > 0, i.wrapping_sub(W)), (z + 1 < W, i + W)];
                // Beside a place that is dark up to there; and the lowest itself, for what is below it.
                let top = near.iter().filter(|n| n.0).map(|n| open[n.1]).max().unwrap_or(0);
                self.waiting[15].extend((open[i]..top).map(|y| (y * W * W + i) as u32));
            }
        }
    }

    fn flood(&mut self, kind: usize, height: usize) {
        for l in (2..16u8).rev() {
            while let Some(at) = self.waiting[l as usize].pop() {
                let at = at as usize;
                // Overtaken by a brighter light.
                if self.light[kind][at] != l {
                    continue;
                }
                let (y, z, x) = (at / (W * W), at / W % W, at % W);
                let near = [(y > 0, at.wrapping_sub(W * W)), (y + 1 < height, at + W * W), (z > 0, at.wrapping_sub(W)), (z + 1 < W, at + W), (x > 0, at.wrapping_sub(1)), (x + 1 < W, at + 1)];
                for (d, (there, n)) in near.into_iter().enumerate() {
                    if !there {
                        continue;
                    }
                    let next = spread(l, self.optics[n] >> 4, kind == 0 && d == 0);
                    if next > self.light[kind][n] {
                        self.light[kind][n] = next;
                        if next > 1 {
                            self.waiting[next as usize].push(n as u32);
                        }
                    }
                }
            }
        }
        self.waiting[1].clear();
    }
}

/// Each cell's colours evened out with those up to two cells away.
fn greens(nine: &[&Column; 9]) -> [Tint; 16] {
    let cell = |x: usize, z: usize| nine[z / 4 * 3 + x / 4].tints[z % 4 * 4 + x % 4];
    std::array::from_fn(|i| {
        let mut sum = [[0u32; 3]; 3];
        for z in 0..5 {
            for x in 0..5 {
                let t = cell(i % 4 + 2 + x, i / 4 + 2 + z);
                sum.iter_mut().flatten().zip(t.iter().flatten()).for_each(|(s, &v)| *s += v as u32);
            }
        }
        sum.map(|c| c.map(|v| (v / 25) as u8))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::Blocks;
    use crate::edit::light;
    use crate::format::index;
    /// Hills, overhangs, caves, water and lamps: each column alone must get the light that all get together.
    #[test]
    fn a_column_by_itself_is_lit_as_the_whole_land_is() {
        let states = crate::blocks::tests::states();
        let blocks = Blocks::new(&states);
        let optics: Vec<(u8, u8)> = states.iter().map(|s| (s.opacity, s.glow)).collect();
        let id = |n: &str| blocks.state(n).unwrap();
        let (stone, torch, water) = (id("stone"), id("torch"), id("water[level=0]"));
        let mut seed = 5u32;
        let mut random = |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) % n
        };
        let mut raw = Vec::new();
        for i in 0..25 {
            let mut c = Column { x: i % 5, z: i / 5, sections: vec![Some(Section::new(0)), Some(Section::new(0)), None, None], tints: [[[i as u8 * 10; 3]; 3]; 16], ..Default::default() };
            for z in 0..S {
                for x in 0..S {
                    let height = 12 + ((c.x as usize * S + x) / 7 * 5 + (c.z as usize * S + z) / 9 * 3) % 17;
                    for y in 0..height {
                        let cave = (y / 4 + x / 5 + z / 6) % 3 == 0;
                        let b = if cave { if random(90) == 0 { torch } else { 0 } } else if random(40) == 0 { water } else { stone };
                        c.sections[y / S].as_mut().unwrap().blocks[index(x, y % S, z)] = b;
                    }
                }
            }
            raw.push(c);
        }
        let mut all = raw.clone();
        light(&mut all, &optics);
        let mut f = Finisher::default();
        for at in [6, 7, 12, 18] {
            let one = f.finish(std::array::from_fn(|i| &raw[at + i % 3 + i / 3 * 5 - 6]), &optics);
            for (y, (a, b)) in one.sections.iter().zip(&all[at].sections).enumerate() {
                let full = Section::new(15);
                let (a, b) = (a.as_ref().unwrap_or(&full), b.as_ref().unwrap_or(&full));
                assert_eq!((a.light == b.light, a.blocks == b.blocks), (true, true), "column {at}, section {y}");
            }
        }
        // 120 in the middle; ten less or more for a column to the side, fifty for one in the other direction.
        let t = f.finish(std::array::from_fn(|i| &raw[12 + i % 3 + i / 3 * 5 - 6]), &optics).tints;
        assert_eq!((t[0][0][0], t[5][1][1], t[15][2][2]), (96, 108, 144));
    }
}
