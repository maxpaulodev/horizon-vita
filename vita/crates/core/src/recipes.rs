//! Recipes of the crafting table, the furnaces and the stonecutter.
use crate::blocks::Blocks;
use crate::items::{Inventory, Stack, by_name, most};
use crate::pack::{Cook, pack};
use std::collections::HashMap;

/// Where a recipe is made.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    /// 0 high: in any order.
    pub wide: u8,
    pub high: u8,
    /// For each cell the set of items that will do, as a place in [`Recipes::sets`]; `NONE` for an empty one.
    pub cells: Vec<u16>,
    pub makes: Stack,
    /// Where the recipe book has it, and the group it belongs to there; 0 for none.
    pub page: u8,
    pub group: u16,
}
pub const NONE: u16 = u16::MAX;

#[derive(Default)]
pub struct Recipes {
    pub sets: Vec<Vec<u16>>,
    pub craft: Vec<Recipe>,
    /// For the three furnaces: what an item becomes, and in how many ticks.
    pub cook: [HashMap<u16, (Stack, u16, f32)>; 3],
    /// What a stone can be cut to.
    pub cut: Vec<(u16, Stack)>,
    /// What villagers may offer.
    pub market: crate::deals::Market,
}

impl Recipes {
    pub fn new(blocks: &Blocks) -> Self {
        let mut out = Self::default();
        let Some(p) = pack() else { return out };
        let find = |n: &str| by_name(blocks, n);
        out.market = crate::deals::Market::new(blocks);
        out.sets = p.sets.iter().map(|s| s.iter().filter_map(|n| find(n)).collect()).collect();
        let mut groups: Vec<&str> = vec![""];
        for r in &p.recipes {
            // What is written on it comes after a bar.
            let (name, more) = r.makes.split_once('|').unwrap_or((&r.makes, ""));
            let Some(item) = find(name) else { continue };
            let more = crate::extra::parse(blocks, more);
            if r.cells.iter().any(|&c| c != NONE && out.sets.get(c as usize).is_none_or(Vec::is_empty)) {
                continue;
            }
            let group = groups.iter().position(|g| *g == r.group).unwrap_or_else(|| {
                groups.push(&r.group);
                groups.len() - 1
            }) as u16;
            out.craft.push(Recipe { wide: r.wide, high: r.high, cells: r.cells.clone(), makes: Stack { more, ..Stack::new(item, r.count) }, page: r.page, group });
        }
        for c in &p.cooking {
            let (Some(item), Some(from)) = (find(&c.makes), out.sets.get(c.from as usize)) else { continue };
            for &f in from {
                match c.kind {
                    Cook::Stonecutter => out.cut.push((f, Stack::new(item, c.count))),
                    k => {
                        out.cook[k as usize].insert(f, (Stack::new(item, c.count), c.ticks, c.worth));
                    }
                }
            }
        }
        out
    }
    fn fits(&self, cell: u16, s: &Stack) -> bool {
        if cell == NONE { s.empty() } else { !s.empty() && self.sets[cell as usize].contains(&s.item) }
    }
    /// What a square grid of `side` makes.
    pub fn made(&self, grid: &[Stack], side: usize) -> Option<Stack> {
        let full: Vec<usize> = (0..grid.len()).filter(|&i| !grid[i].empty()).collect();
        let (x0, x1) = (full.iter().map(|i| i % side).min()?, full.iter().map(|i| i % side).max()?);
        let (y0, y1) = (full.iter().map(|i| i / side).min()?, full.iter().map(|i| i / side).max()?);
        let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
        self.craft.iter().find(|r| {
            if r.high == 0 {
                return self.any_order(r, &full.iter().map(|&i| grid[i]).collect::<Vec<_>>());
            }
            (r.wide as usize, r.high as usize) == (w, h) && [false, true].iter().any(|&flip| {
                (0..w * h).all(|i| {
                    let x = if flip { w - 1 - i % w } else { i % w };
                    self.fits(r.cells[i], &grid[(y0 + i / w) * side + x0 + x])
                })
            })
        }).map(|r| r.makes)
    }
    fn any_order(&self, r: &Recipe, have: &[Stack]) -> bool {
        if r.cells.len() != have.len() {
            return false;
        }
        // Few enough to try: the narrowest wishes choose first.
        let mut cells = r.cells.clone();
        cells.sort_by_key(|&c| self.sets[c as usize].len());
        let mut used = vec![false; have.len()];
        cells.iter().all(|&c| match (0..have.len()).find(|&i| !used[i] && self.fits(c, &have[i])) {
            Some(i) => {
                used[i] = true;
                true
            }
            None => false,
        })
    }
    /// The items a recipe would take from an inventory, one for each cell, or nothing when it lacks some.
    pub fn takes(&self, r: &Recipe, inventory: &Inventory) -> Option<Vec<u16>> {
        let mut left: Vec<(u16, u8)> = inventory.slots.iter().filter(|s| !s.empty()).map(|s| (s.item, s.count)).collect();
        r.cells.iter().filter(|&&c| c != NONE).map(|&c| {
            let set = &self.sets[c as usize];
            let l = left.iter_mut().find(|l| l.1 > 0 && set.contains(&l.0))?;
            l.1 -= 1;
            Some(l.0)
        }).collect()
    }
    /// Makes a recipe straight from the inventory; the result, or nothing when it lacks some.
    pub fn craft_from(&self, r: &Recipe, inventory: &mut Inventory, blocks: &Blocks) -> Option<Stack> {
        let takes = self.takes(r, inventory)?;
        for item in takes {
            inventory.remove(item);
            if let Some(back) = left_over(blocks, item) {
                inventory.give(back);
            }
        }
        Some(r.makes)
    }
    /// Where its cells go on a grid of `side`, in the middle as far as that goes (`PlaceRecipeHelper.placeRecipe`).
    pub fn spots(r: &Recipe, side: usize) -> Vec<(usize, u16)> {
        let (wide, high) = if r.high == 0 { (side, side) } else { (r.wide as usize, r.high as usize) };
        let off = [side.saturating_sub(wide) / 2, side.saturating_sub(high) / 2];
        r.cells.iter().enumerate().filter(|c| *c.1 != NONE).map(|(i, &c)| ((off[1] + i / wide) * side + off[0] + i % wide, c)).collect()
    }
    /// Whether it can be laid on a grid of `side`.
    pub fn on(r: &Recipe, side: u8) -> bool {
        if r.high == 0 { r.cells.len() <= (side * side) as usize } else { r.wide <= side && r.high <= side }
    }
    /// Whether so much more of an item has a place on a stack.
    pub fn room(on: &Stack, more: &Stack) -> bool {
        on.empty() || on.like(more) && on.count as u16 + more.count as u16 <= most(more.item) as u16
    }
}
/// What stays of an ingredient: the bucket, the bottle.
pub fn left_over(blocks: &Blocks, item: u16) -> Option<Stack> {
    let name = crate::items::name(blocks, item);
    let back = if name.ends_with("_bucket") { "bucket" } else if name == "honey_bottle" || name == "dragon_breath" { "glass_bottle" } else { return None };
    by_name(blocks, back).map(|i| Stack::new(i, 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 1 planks, 2 other planks, 3 stick, 4 coal; made: 10 table, 11 sticks, 12 torch, 13 axe, 14 dye.
    fn book() -> Recipes {
        let r = |wide, high, cells: &[u16], item, n| Recipe { wide, high, cells: cells.to_vec(), makes: Stack::new(item, n), page: 0, group: 0 };
        Recipes {
            sets: vec![vec![1, 2], vec![3], vec![4], vec![1]],
            craft: vec![r(2, 2, &[0; 4], 10, 1), r(1, 2, &[0, 0], 11, 4), r(1, 2, &[2, 1], 12, 4), r(2, 3, &[0, 0, 0, 1, NONE, 1], 13, 1), r(0, 0, &[0, 3], 14, 2)],
            ..Default::default()
        }
    }
    fn grid(cells: &[u16]) -> Vec<Stack> {
        cells.iter().map(|&c| if c == 0 { Stack::default() } else { Stack::new(c, 5) }).collect()
    }
    #[test]
    fn a_grid_makes_what_lies_on_it_anywhere_and_mirrored() {
        let b = book();
        let made = |cells: &[u16], side| b.made(&grid(cells), side).map(|s| (s.item, s.count));
        assert_eq!(made(&[1, 2, 2, 1], 2), Some((10, 1)));
        assert_eq!(made(&[0, 0, 0, 0, 1, 1, 0, 1, 1], 3), Some((10, 1)));
        assert_eq!(made(&[0, 4, 0, 0, 3, 0, 0, 0, 0], 3), Some((12, 4)));
        assert_eq!(made(&[0, 3, 0, 0, 4, 0, 0, 0, 0], 3), None);
        assert_eq!(made(&[1, 1, 0, 1, 3, 0, 0, 3, 0], 3), Some((13, 1)));
        assert_eq!(made(&[1, 1, 0, 3, 1, 0, 3, 0, 0], 3), Some((13, 1)));
        assert_eq!(made(&[1, 1, 1, 0, 0, 0, 0, 0, 0], 3), None);
        assert_eq!(made(&[0; 9], 3), None);
        // In any order, the one that only planks 1 will do for not taken by the other wish.
        assert_eq!((made(&[1, 0, 0, 2], 2), made(&[2, 0, 0, 2], 2)), (Some((14, 2)), None));
    }
    #[test]
    fn crafting_from_the_bag_takes_what_it_needs_and_no_more() {
        let b = book();
        let blocks = Blocks::new(&crate::blocks::tests::states());
        let mut i = Inventory::default();
        i.add(1, 2);
        i.add(2, 1);
        assert!(b.takes(&b.craft[0], &i).is_none());
        assert_eq!(b.craft_from(&b.craft[1], &mut i, &blocks), Some(Stack::new(11, 4)));
        assert_eq!((i.count(1) + i.count(2), b.craft_from(&b.craft[1], &mut i, &blocks)), (1, None));
    }
}
