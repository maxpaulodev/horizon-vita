//! Lights a world that comes without light: sky light straight down, then both kinds spread a level a block.
use horizon_vita_core::DIRS;
use horizon_vita_core::format::{Column, S, Section, index};
use std::collections::{HashMap, VecDeque};

/// Per state: how much light a block takes away (15 = all) and gives.
pub struct Optics {
    pub blocks: Vec<u8>,
    pub glows: Vec<u8>,
}

pub fn light(columns: &mut [Column], optics: &Optics) {
    let at: HashMap<(i32, i32), usize> = columns.iter().enumerate().map(|(i, c)| ((c.x, c.z), i)).collect();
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
                        let b = s.blocks[i] as usize;
                        let l = if shift == 4 {
                            sky = sky.saturating_sub(optics.blocks[b]);
                            sky
                        } else {
                            optics.glows[b]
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
            for d in DIRS {
                let (nx, ny, nz) = (x + d[0], y + d[1], z + d[2]);
                if !(0..top).contains(&ny) {
                    continue;
                }
                let Some(&c) = at.get(&(nx >> 4, nz >> 4)) else { continue };
                let Some(s) = &mut columns[c].sections[ny as usize / S] else { continue };
                let i = index((nx & 15) as usize, ny as usize % S, (nz & 15) as usize);
                let n = l.saturating_sub(optics.blocks[s.blocks[i] as usize].max(1));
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
        let mut c = vec![Column { x: 0, z: 0, sections: vec![Some(s), None], tints: [[[0; 3]; 3]; 16] }];
        c[0].sections[0].as_mut().unwrap().blocks[index(0, 8, 0)] = 0;
        c[0].sections[0].as_mut().unwrap().blocks[index(15, 2, 15)] = 2;
        light(&mut c, &Optics { blocks: vec![0, 15, 15], glows: vec![0, 0, 14] });
        let l = |x, y, z| c[0].sections[0].as_ref().unwrap().light[index(x, y, z)];
        assert_eq!((l(5, 9, 5) >> 4, l(0, 7, 0) >> 4, l(3, 7, 0) >> 4, l(5, 8, 5)), (15, 15, 12, 0));
        assert_eq!((l(14, 2, 15) & 15, l(13, 2, 15) & 15), (13, 12));
    }
}
