//! Minecraft's path search over walkable blocks: `PathFinder` with `WalkNodeEvaluator`, ported from Horizon's
//! `mobs/path.rs` for the blocks and mobs of this client.
use crate::blocks::{Way, World};
use std::collections::BinaryHeap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Blocked,
    Open,
    Walkable,
    Water,
    WaterBorder,
    Lava,
    Fence,
}

/// What walking through costs a mob; below zero it never does.
#[derive(Clone, Copy, Debug)]
pub struct Costs {
    pub water: f32,
    pub border: f32,
}
impl Costs {
    fn of(&self, k: Kind) -> f32 {
        match k {
            Kind::Open | Kind::Walkable => 0.0,
            Kind::Water => self.water,
            Kind::WaterBorder => self.border,
            Kind::Blocked | Kind::Lava | Kind::Fence => -1.0,
        }
    }
}

/// What somebody moves through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Medium {
    Ground,
    Water,
    Air,
    /// Along the ground as well as through water.
    Both,
}
impl Medium {
    fn takes(self, k: Kind, below: impl FnOnce() -> Kind) -> bool {
        match self {
            Medium::Water => k == Kind::Water,
            Medium::Air => matches!(k, Kind::Open | Kind::Walkable | Kind::WaterBorder),
            _ => k == Kind::Water || k == Kind::Open && matches!(below(), Kind::Blocked | Kind::Water),
        }
    }
}
/// Whether nothing lies between two places for somebody of this medium.
pub fn open_between(w: &dyn World, a: [f64; 3], b: [f64; 3], medium: Medium, wet: bool) -> bool {
    if medium == Medium::Both && !wet {
        return false;
    }
    let l = super::distance2(a, b).sqrt();
    let n = (l * 2.0).ceil().max(1.0) as i32;
    (1..=n).all(|i| {
        let p: [i32; 3] = std::array::from_fn(|k| (a[k] + (b[k] - a[k]) * i as f64 / n as f64).floor() as i32);
        let k = state(w, p[0], p[1], p[2]);
        if medium == Medium::Air { k == Kind::Open } else { k == Kind::Water }
    })
}

#[derive(Clone, Copy, Debug)]
pub struct Walker {
    pub at: [f64; 3],
    pub width: f32,
    pub height: f32,
    pub on_ground: bool,
    pub costs: Costs,
    /// The deepest drop it takes.
    pub drop: i32,
    /// Whether closed doors are no hindrance to it.
    pub doors: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Path {
    pub nodes: Vec<[i32; 3]>,
    pub next: usize,
    /// Whether it leads all the way.
    pub reached: bool,
}
impl Path {
    pub fn done(&self) -> bool {
        self.next >= self.nodes.len()
    }
    /// Where a mob of this width stands on a node.
    pub fn spot(&self, i: usize, width: f32) -> [f64; 3] {
        let half = (width + 1.0).floor() as f64 * 0.5;
        let n = self.nodes[i];
        [n[0] as f64 + half, n[1] as f64, n[2] as f64 + half]
    }
}

/// The blocks round a search, each asked of the world once: what it is, what it is to a mob, and its node.
struct Grid {
    corner: [i32; 3],
    ways: Vec<u8>,
    kinds: Vec<u8>,
    nodes: Vec<u16>,
}
const WIDE: i32 = 48;
const TALL: i32 = 24;
const CELLS: usize = (WIDE * WIDE * TALL) as usize;
const UNKNOWN: u8 = 255;
impl Grid {
    fn at(&self, p: [i32; 3]) -> Option<usize> {
        let [x, y, z]: [i32; 3] = std::array::from_fn(|i| p[i] - self.corner[i]);
        ((0..WIDE).contains(&x) && (0..TALL).contains(&y) && (0..WIDE).contains(&z)).then(|| ((y * WIDE + z) * WIDE + x) as usize)
    }
}
const KINDS: [Kind; 7] = [Kind::Blocked, Kind::Open, Kind::Walkable, Kind::Water, Kind::WaterBorder, Kind::Lava, Kind::Fence];

/// `getPathTypeFromState`; unloaded land is blocked.
fn state(w: &dyn World, x: i32, y: i32, z: i32) -> Kind {
    match w.info(x, y, z).map(|i| i.way) {
        None | Some(Way::Blocked) => Kind::Blocked,
        Some(Way::Open) => Kind::Open,
        Some(Way::Water) => Kind::Water,
        Some(Way::Lava) => Kind::Lava,
        Some(Way::Fence) => Kind::Fence,
    }
}
/// Whether a door of wood is there, and shut.
pub fn closed(w: &dyn World, [x, y, z]: [i32; 3]) -> bool {
    w.info(x, y, z).is_some_and(|i| i.kind == crate::blocks::Kind::Door && i.way != Way::Open && i.block != "iron_door")
}
/// `getPathTypeStatic`: open blocks over something to stand on can be walked, beside water at a cost.
pub fn kind(w: &dyn World, x: i32, y: i32, z: i32) -> Kind {
    kind_by(&mut |x, y, z| state(w, x, y, z), x, y, z)
}
fn kind_by(state: &mut impl FnMut(i32, i32, i32) -> Kind, x: i32, y: i32, z: i32) -> Kind {
    let here = state(x, y, z);
    if here != Kind::Open {
        return here;
    }
    match state(x, y - 1, z) {
        Kind::Blocked | Kind::Fence => {}
        _ => return Kind::Open,
    }
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if (dx != 0 || dz != 0) && matches!(state(x + dx, y + dy, z + dz), Kind::Water | Kind::Lava) {
                    return Kind::WaterBorder;
                }
            }
        }
    }
    Kind::Walkable
}
/// The height one stands at in a block: the top of what is under it.
pub fn floor(w: &dyn World, x: i32, y: i32, z: i32) -> f64 {
    let top = w.info(x, y - 1, z).map_or(1.0, |i| i.boxes.iter().map(|b| b[4]).fold(0.0, f32::max));
    (y - 1) as f64 + top as f64
}

#[derive(Clone, Copy)]
struct Node {
    at: [i32; 3],
    cost: f32,
    g: f32,
    h: f32,
    walked: f32,
    from: u32,
    closed: bool,
    open: bool,
}
#[derive(PartialEq)]
struct Open(f32, u32);
impl Eq for Open {}
impl PartialOrd for Open {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Open {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        // The smallest first, the oldest of equals.
        o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
    }
}

struct Finder<'a> {
    w: &'a dyn World,
    m: &'a Walker,
    nodes: Vec<Node>,
    grid: Grid,
    size: [i32; 2],
}
impl Finder<'_> {
    fn block(&mut self, x: i32, y: i32, z: i32) -> Kind {
        let Some(i) = self.grid.at([x, y, z]) else { return Kind::Blocked };
        if self.grid.ways[i] == UNKNOWN {
            self.grid.ways[i] = if self.m.doors && closed(self.w, [x, y, z]) { Kind::Open } else { state(self.w, x, y, z) } as u8;
        }
        KINDS[self.grid.ways[i] as usize]
    }
    /// `getPathTypeOfMob`: the worst of what its box would touch.
    fn kind(&mut self, x: i32, y: i32, z: i32) -> Kind {
        let Some(cell) = self.grid.at([x, y, z]) else { return Kind::Blocked };
        if self.grid.kinds[cell] != UNKNOWN {
            return KINDS[self.grid.kinds[cell] as usize];
        }
        let (mut worst, mut highest) = (Kind::Open, -1.0);
        let first = kind_by(&mut |x, y, z| self.block(x, y, z), x, y, z);
        let single = self.size == [1, 1];
        'all: for dx in 0..self.size[0] {
            for dy in 0..self.size[1] {
                for dz in 0..self.size[0] {
                    let k = if dx + dy + dz == 0 { first } else { kind_by(&mut |x, y, z| self.block(x, y, z), x + dx, y + dy, z + dz) };
                    let c = self.m.costs.of(k);
                    if k == Kind::Fence || c < 0.0 {
                        worst = k;
                        highest = 1.0;
                        break 'all;
                    }
                    // Of equal costs the later kind counts: walkable before open.
                    if c > highest || c == highest && k as u8 > worst as u8 {
                        (worst, highest) = (k, c);
                    }
                }
            }
        }
        let k = if single { first } else if self.size[0] == 1 && first == Kind::Open && worst != Kind::Open && highest == 0.0 { Kind::Open } else { worst };
        self.grid.kinds[cell] = k as u8;
        k
    }
    fn node(&mut self, at: [i32; 3], cost: f32) -> u32 {
        // Only blocks with a kind of their own are asked for, and those lie on the grid.
        let cell = self.grid.at(at).unwrap_or(0);
        let i = self.grid.nodes[cell] as u32;
        if i == u16::MAX as u32 {
            self.grid.nodes[cell] = self.nodes.len() as u16;
            self.nodes.push(Node { at, cost, g: 0.0, h: 0.0, walked: 0.0, from: u32::MAX, closed: false, open: false });
        } else {
            let n = &mut self.nodes[i as usize];
            n.cost = n.cost.max(cost);
            return i;
        }
        self.nodes.len() as u32 - 1
    }
    /// `findAcceptedNode`: where a step to this column ends, up a block or down a drop.
    fn accept(&mut self, x: i32, y: i32, z: i32, jump: bool, height: f64) -> Option<u32> {
        if floor(self.w, x, y, z) - height > 1.125 {
            return None;
        }
        let k = self.kind(x, y, z);
        let c = self.m.costs.of(k);
        match k {
            Kind::Walkable | Kind::Water | Kind::WaterBorder if c >= 0.0 => Some(self.node([x, y, z], c)),
            Kind::Open => {
                for cy in (y - self.m.drop..y).rev() {
                    let k = self.kind(x, cy, z);
                    if k != Kind::Open {
                        let c = self.m.costs.of(k);
                        return (c >= 0.0).then(|| self.node([x, cy, z], c));
                    }
                }
                None
            }
            Kind::Blocked if jump => self.accept(x, y + 1, z, false, height),
            _ => None,
        }
    }
    fn start(&mut self) -> [i32; 3] {
        let p = self.m.at;
        let [x, z] = [p[0], p[2]].map(|v| v.floor() as i32);
        let mut y = p[1].floor() as i32;
        if self.block(x, y, z) == Kind::Water {
            while self.block(x, y + 1, z) == Kind::Water {
                y += 1;
            }
        } else if self.m.on_ground {
            y = (p[1] + 0.5).floor() as i32;
        } else {
            while y > self.w.heights().0 && self.block(x, y - 1, z) == Kind::Open {
                y -= 1;
            }
        }
        let usable = |s: &mut Self, x, z| {
            let k = s.kind(x, y, z);
            k != Kind::Open && s.m.costs.of(k) >= 0.0
        };
        if !usable(self, x, z) {
            let h = self.m.width as f64 / 2.0;
            for (a, b) in [(-h, -h), (-h, h), (h, -h), (h, h)] {
                let (cx, cz) = ((p[0] + a).floor() as i32, (p[2] + b).floor() as i32);
                if usable(self, cx, cz) {
                    return [cx, y, cz];
                }
            }
        }
        [x, y, z]
    }
}

/// The way from a mob to a block, or to the closest it can get. Gives up after `most` nodes.
pub fn find(w: &dyn World, m: &Walker, to: [i32; 3], reach: i32, range: f32, most: usize) -> Option<Path> {
    let size = [(m.width + 1.0).floor() as i32, (m.height + 1.0).floor() as i32];
    let feet = m.at.map(|v| v.floor() as i32);
    let grid = Grid { corner: [feet[0] - WIDE / 2, feet[1] - TALL / 2, feet[2] - WIDE / 2], ways: vec![UNKNOWN; CELLS], kinds: vec![UNKNOWN; CELLS], nodes: vec![u16::MAX; CELLS] };
    let mut f = Finder { w, m, nodes: Vec::with_capacity(256), grid, size };
    let distance = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| ((a[i] - b[i]) as f32).powi(2)).sum::<f32>().sqrt();
    let blocks = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<i32>();
    let begin = f.start();
    let first = f.node(begin, 0.0);
    let mut heap = BinaryHeap::from([Open(0.0, first)]);
    f.nodes[first as usize].open = true;
    f.nodes[first as usize].h = distance(begin, to);
    let (mut best, mut best_h, mut reached) = (first, distance(begin, to), false);
    let mut seen = 0;
    while let Some(Open(_, i)) = heap.pop() {
        let n = f.nodes[i as usize];
        if n.closed {
            continue;
        }
        seen += 1;
        if seen >= most {
            break;
        }
        f.nodes[i as usize].closed = true;
        if blocks(n.at, to) <= reach {
            (best, reached) = (i, true);
            break;
        }
        if distance(n.at, begin) >= range {
            continue;
        }
        let [x, y, z] = n.at;
        let above = f.kind(x, y + 1, z);
        let jump = f.m.costs.of(above) >= 0.0;
        let height = floor(w, x, y, z);
        // North, east, south, west; the diagonals need both their sides clear.
        const STEPS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        let sides: [Option<u32>; 4] = std::array::from_fn(|d| f.accept(x + STEPS[d].0, y, z + STEPS[d].1, jump, height));
        let mut next = [None; 8];
        next[..4].copy_from_slice(&sides);
        for d in 0..4 {
            let e = (d + 1) % 4;
            let passes = |s: Option<u32>| s.is_some_and(|s| f.nodes[s as usize].at[1] <= y);
            let narrow = f.m.width >= 0.5 || (sides[d].is_some() && sides[e].is_some());
            if passes(sides[d]) && passes(sides[e]) && narrow {
                next[4 + d] = f.accept(x + STEPS[d].0 + STEPS[e].0, y, z + STEPS[d].1 + STEPS[e].1, jump, height);
            }
        }
        for j in next.into_iter().flatten() {
            let to_next = distance(n.at, f.nodes[j as usize].at);
            let t = &mut f.nodes[j as usize];
            if t.closed {
                continue;
            }
            let (walked, g) = (n.walked + to_next, n.g + to_next + t.cost);
            if walked < range && (!t.open || g < t.g) {
                (t.from, t.g, t.walked, t.open) = (i, g, walked, true);
                t.h = distance(t.at, to);
                if t.h < best_h {
                    (best, best_h) = (j, t.h);
                }
                heap.push(Open(g + t.h * 1.5, j));
            }
        }
    }
    let mut nodes = vec![f.nodes[best as usize].at];
    let mut i = best;
    while f.nodes[i as usize].from != u32::MAX {
        i = f.nodes[i as usize].from;
        nodes.push(f.nodes[i as usize].at);
    }
    nodes.reverse();
    Some(Path { nodes, next: 0, reached })
}

/// The way of those that swim or fly, through blocks on every side: `SwimNodeEvaluator`, `FlyNodeEvaluator` and
/// `AmphibiousNodeEvaluator`.
pub fn float(w: &dyn World, m: &Walker, medium: Medium, to: [i32; 3], reach: i32, range: f32, most: usize) -> Option<Path> {
    let from = [m.at[0].floor() as i32, (m.at[1] + if medium == Medium::Both { 0.5 } else { 0.0 }).floor() as i32, m.at[2].floor() as i32];
    let wet = state(w, from[0], from[1], from[2]) == Kind::Water;
    let middle = |p: [i32; 3]| p.map(|v| v as f64 + 0.5);
    // Mostly nothing is in the way.
    if open_between(w, middle(from), middle(to), medium, wet) {
        return Some(Path { nodes: vec![from, to], next: 1, reached: true });
    }
    let tall = (m.height + 0.99).floor().max(1.0) as i32;
    let grid = Grid { corner: [from[0] - WIDE / 2, from[1] - TALL / 2, from[2] - WIDE / 2], ways: vec![UNKNOWN; CELLS], kinds: Vec::new(), nodes: vec![u16::MAX; CELLS] };
    let mut f = Finder { w, m, nodes: Vec::with_capacity(128), grid, size: [1, tall] };
    let distance = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| ((a[i] - b[i]) as f32).powi(2)).sum::<f32>().sqrt();
    let blocks = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<i32>();
    let fits = |f: &mut Finder, p: [i32; 3]| {
        (0..tall).all(|y| {
            let k = f.block(p[0], p[1] + y, p[2]);
            if y == 0 { medium.takes(k, || f.block(p[0], p[1] - 1, p[2])) } else { matches!(k, Kind::Open | Kind::Water) && (medium != Medium::Air || k == Kind::Open) }
        })
    };
    let first = f.node(from, 0.0);
    let mut heap = BinaryHeap::from([Open(0.0, first)]);
    let (mut best, mut best_h, mut reached) = (first, distance(from, to), false);
    let mut seen = 0;
    while let Some(Open(_, i)) = heap.pop() {
        let n = f.nodes[i as usize];
        if n.closed {
            continue;
        }
        seen += 1;
        if seen >= most {
            break;
        }
        f.nodes[i as usize].closed = true;
        if blocks(n.at, to) <= reach {
            (best, reached) = (i, true);
            break;
        }
        if distance(n.at, from) >= range {
            continue;
        }
        const STEPS: [[i32; 3]; 14] = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0], [0, -1, 0], [1, 1, 0], [-1, 1, 0], [0, 1, 1], [0, 1, -1], [1, -1, 0], [-1, -1, 0], [0, -1, 1], [0, -1, -1]];
        for d in STEPS {
            let p: [i32; 3] = std::array::from_fn(|i| n.at[i] + d[i]);
            if f.grid.at(p).is_none() || !fits(&mut f, p) {
                continue;
            }
            // Round a corner only where there is room.
            if d[1] != 0 && (d[0] != 0 || d[2] != 0) {
                let over = if d[1] > 0 { [n.at[0], n.at[1] + 1, n.at[2]] } else { [p[0], p[1] + 1, p[2]] };
                if !matches!(f.block(over[0], over[1], over[2]), Kind::Open | Kind::Water) {
                    continue;
                }
            }
            let j = f.node(p, 0.0);
            let step = distance(n.at, p);
            let g = n.g + step;
            let o = &mut f.nodes[j as usize];
            if o.closed || o.open && g >= o.g {
                continue;
            }
            let h = distance(p, to);
            (o.g, o.h, o.from, o.open) = (g, h, i, true);
            if h < best_h {
                (best, best_h) = (j, h);
            }
            heap.push(Open(g + h * 1.5, j));
        }
    }
    let mut nodes = Vec::new();
    let mut i = best;
    while i != u32::MAX {
        nodes.push(f.nodes[i as usize].at);
        i = f.nodes[i as usize].from;
    }
    nodes.reverse();
    (nodes.len() > 1).then_some(Path { nodes, next: 1, reached })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::tests::Field;
    fn walker(at: [f64; 3]) -> Walker {
        Walker { at, width: 0.6, height: 1.95, on_ground: true, costs: Costs { water: 8.0, border: 8.0 }, drop: 3, doors: false }
    }
    #[test]
    fn goes_round_a_wall_and_up_a_step() {
        let mut w = Field::new();
        for z in -3..=3 {
            for y in 64..67 {
                w.put([4, y, z], "stone");
            }
        }
        (6..12).for_each(|x| (-6..=6).for_each(|z| w.put([x, 64, z], "stone")));
        let p = find(&w, &walker([0.5, 64.0, 0.5]), [8, 65, 0], 0, 32.0, 400).unwrap();
        assert!(p.reached && *p.nodes.last().unwrap() == [8, 65, 0]);
        assert!(p.nodes.iter().any(|n| n[2].abs() > 3), "{:?}", p.nodes);
        assert!(p.nodes.windows(2).all(|n| n[1][1] - n[0][1] <= 1));
    }
    #[test]
    fn a_fence_and_a_deep_drop_are_not_crossed() {
        let mut w = Field::new();
        // An island: fenced on one side, a pit all round.
        for x in -4i32..=4 {
            for z in -4i32..=4 {
                if x.abs().max(z.abs()) == 4 {
                    (50..64).for_each(|y| {
                        w.set.insert([x, y, z], 0);
                    });
                }
            }
        }
        (-3..=3).for_each(|z| w.put([2, 64, z], "oak_fence"));
        let p = find(&w, &walker([0.5, 64.0, 0.5]), [10, 64, 0], 0, 32.0, 400).unwrap();
        assert!(!p.reached && p.nodes.iter().all(|n| n[0] < 2 && n[1] == 64), "{:?}", p.nodes);
    }
    #[test]
    fn a_two_block_gap_is_too_low_for_the_tall() {
        let mut w = Field::new();
        (-20..=20).for_each(|z| (0..8).filter(|&y| y != 0).for_each(|y| w.put([4, 64 + y, z], "stone")));
        let tall = walker([0.5, 64.0, 0.5]);
        assert!(!find(&w, &tall, [8, 64, 0], 0, 24.0, 400).unwrap().reached);
        let small = Walker { height: 0.9, width: 0.4, ..tall };
        assert!(find(&w, &small, [8, 64, 0], 0, 24.0, 400).unwrap().reached);
    }
}
