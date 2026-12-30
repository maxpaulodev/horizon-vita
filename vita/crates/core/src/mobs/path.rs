//! Minecraft's path search over walkable blocks: `PathFinder` with `WalkNodeEvaluator`, ported from Horizon's
//! `mobs/path.rs` for the blocks and mobs of this client.
use crate::blocks::{Way, World};
use std::collections::BinaryHeap;

/// `PathType`, in its order: of two that cost the same the later one counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Blocked,
    Open,
    Walkable,
    /// A door of wood, for those that open them.
    DoorShut,
    Trap,
    Snow,
    OverSnow,
    Fence,
    Lava,
    Water,
    WaterBorder,
    Rail,
    /// Rails, for whoever does not walk along them.
    RailAcross,
    NearFire,
    Fire,
    NearHarm,
    Harm,
    Doorway,
    Door,
    Leaves,
    Sticky,
    Careful,
    OverTrap,
    /// `BIG_MOBS_CLOSE_TO_DANGER`.
    Beside,
}
const COUNT: usize = Kind::Beside as usize + 1;
const KINDS: [Kind; COUNT] = {
    use Kind as K;
    [K::Blocked, K::Open, K::Walkable, K::DoorShut, K::Trap, K::Snow, K::OverSnow, K::Fence, K::Lava, K::Water, K::WaterBorder, K::Rail, K::RailAcross, K::NearFire, K::Fire, K::NearHarm, K::Harm, K::Doorway, K::Door, K::Leaves, K::Sticky, K::Careful, K::OverTrap, K::Beside]
};

/// What walking through costs a mob (`Mob.getPathfindingMalus`); below zero it never does.
#[derive(Clone, Copy, Debug)]
pub struct Costs([f32; COUNT]);
impl Default for Costs {
    fn default() -> Self {
        use Kind as K;
        let mut c = [0.0; COUNT];
        for k in [K::Blocked, K::Snow, K::Fence, K::Lava, K::RailAcross, K::Harm, K::Door, K::Leaves] {
            c[k as usize] = -1.0;
        }
        for k in [K::Water, K::WaterBorder, K::NearFire, K::NearHarm, K::Sticky] {
            c[k as usize] = 8.0;
        }
        (c[K::Fire as usize], c[K::Beside as usize]) = (16.0, 4.0);
        Self(c)
    }
}
impl Costs {
    pub fn of(&self, k: Kind) -> f32 {
        self.0[k as usize]
    }
    pub fn with(mut self, k: Kind, cost: f32) -> Self {
        self.0[k as usize] = cost;
        self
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
            Medium::Air => matches!(k, Kind::Open | Kind::Doorway | Kind::Rail | Kind::Walkable | Kind::WaterBorder),
            _ => k == Kind::Water || k == Kind::Open && !matches!(below(), Kind::Open | Kind::Lava | Kind::Fire | Kind::Harm),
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
    /// Whether it keeps to the surface of water, or walks on the bottom.
    pub floats: bool,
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
    /// How many places were looked at for it.
    pub cost: usize,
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

/// The blocks round a search, each asked of the world once: what it is, what it is to a mob, and its node. The tables
/// go from one search to the next, for they are large; only what one has touched is wiped after it.
#[derive(Default)]
struct Grid {
    corner: [i32; 3],
    ways: Vec<u8>,
    kinds: Vec<u8>,
    nodes: Vec<u16>,
    touched: Vec<u32>,
}
/// As far as villagers go, 48 blocks to each side.
const WIDE: i32 = 98;
const TALL: i32 = 32;
const CELLS: usize = (WIDE * WIDE * TALL) as usize;
const UNKNOWN: u8 = 255;
thread_local! {
    static SPARE: std::cell::RefCell<Option<Grid>> = const { std::cell::RefCell::new(None) };
}
impl Drop for Grid {
    fn drop(&mut self) {
        if self.ways.is_empty() {
            return;
        }
        for i in self.touched.drain(..) {
            let i = i as usize;
            (self.ways[i], self.kinds[i], self.nodes[i]) = (UNKNOWN, UNKNOWN, u16::MAX);
        }
        let mut own = std::mem::take(self);
        _ = SPARE.try_with(|s| {
            let mut s = s.borrow_mut();
            if s.is_none() {
                *s = Some(std::mem::take(&mut own));
            }
        });
        // There is one already: this one goes for good.
        own.ways.clear();
    }
}
impl Grid {
    fn around(p: [i32; 3]) -> Self {
        let mut g = SPARE.with(|s| s.take()).unwrap_or_else(|| Self { corner: p, ways: vec![UNKNOWN; CELLS], kinds: vec![UNKNOWN; CELLS], nodes: vec![u16::MAX; CELLS], touched: Vec::with_capacity(4096) });
        g.corner = [p[0] - WIDE / 2, p[1] - TALL / 2, p[2] - WIDE / 2];
        g
    }
    fn at(&self, p: [i32; 3]) -> Option<usize> {
        let [x, y, z]: [i32; 3] = std::array::from_fn(|i| p[i] - self.corner[i]);
        ((0..WIDE).contains(&x) && (0..TALL).contains(&y) && (0..WIDE).contains(&z)).then(|| ((y * WIDE + z) * WIDE + x) as usize)
    }
}
/// `getPathTypeFromState`; unloaded land is blocked.
fn state(w: &dyn World, x: i32, y: i32, z: i32) -> Kind {
    match w.info(x, y, z).map(|i| i.way) {
        None | Some(Way::Blocked) => Kind::Blocked,
        Some(Way::Open) => Kind::Open,
        Some(Way::Water) => Kind::Water,
        Some(Way::Lava) => Kind::Lava,
        Some(Way::Fence) => Kind::Fence,
        Some(Way::Trap) => Kind::Trap,
        Some(Way::Snow) => Kind::Snow,
        Some(Way::Rail) => Kind::Rail,
        Some(Way::Burning) => Kind::Fire,
        Some(Way::Harm) => Kind::Harm,
        Some(Way::Doorway) => Kind::Doorway,
        Some(Way::Door) => Kind::Door,
        Some(Way::Leaves) => Kind::Leaves,
        Some(Way::Sticky) => Kind::Sticky,
        Some(Way::Careful) => Kind::Careful,
    }
}
/// Whether a door of wood is there, and shut.
pub fn closed(w: &dyn World, [x, y, z]: [i32; 3]) -> bool {
    w.info(x, y, z).is_some_and(|i| i.way == Way::Door)
}
/// `getPathTypeStatic`: open blocks over something to stand on can be walked, beside water or fire at a cost.
pub fn kind(w: &dyn World, x: i32, y: i32, z: i32) -> Kind {
    kind_by(&mut |x, y, z| state(w, x, y, z), x, y, z)
}
fn kind_by(state: &mut impl FnMut(i32, i32, i32) -> Kind, x: i32, y: i32, z: i32) -> Kind {
    let here = state(x, y, z);
    if here != Kind::Open {
        return here;
    }
    match state(x, y - 1, z) {
        Kind::Open | Kind::Water | Kind::Lava => return Kind::Open,
        k @ (Kind::Fire | Kind::Harm | Kind::Sticky | Kind::Careful) => return k,
        Kind::Snow => return Kind::OverSnow,
        Kind::Trap => return Kind::OverTrap,
        _ => {}
    }
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if dx != 0 || dz != 0 {
                    match state(x + dx, y + dy, z + dz) {
                        Kind::Harm => return Kind::NearHarm,
                        Kind::Fire | Kind::Lava => return Kind::NearFire,
                        Kind::Water => return Kind::WaterBorder,
                        Kind::Careful => return Kind::Careful,
                        _ => {}
                    }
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

/// `CollisionGetter.noCollision`: whether no block reaches into a box.
pub fn clear(w: &dyn World, b: [f64; 6]) -> bool {
    let (lo, hi): ([i32; 3], [i32; 3]) = (std::array::from_fn(|i| b[i].floor() as i32 - (i == 1) as i32), std::array::from_fn(|i| b[i + 3].ceil() as i32 - 1));
    (lo[0]..=hi[0]).all(|x| {
        (lo[1]..=hi[1]).all(|y| {
            (lo[2]..=hi[2]).all(|z| {
                let p = [x, y, z].map(f64::from);
                w.info(x, y, z).is_none_or(|i| !i.boxes.iter().any(|c| (0..3).all(|k| p[k] + (c[k] as f64) < b[k + 3] - 1e-7 && p[k] + c[k + 3] as f64 > b[k] + 1e-7)))
            })
        })
    })
}
/// `GroundPathNavigation.findSurfacePosition`: what floats in the air is looked for below it, what is in the ground above.
pub fn surface(w: &dyn World, to: [i32; 3]) -> [i32; 3] {
    let [x, mut y, z] = to;
    let (low, high) = w.heights();
    let air = |y: i32| w.block(x, y, z) == Some(0);
    if air(y) {
        let mut d = y - 1;
        while d >= low && air(d) {
            d -= 1;
        }
        return [x, if d >= low { d + 1 } else { y }, z];
    }
    while y < high && w.info(x, y, z).is_some_and(|i| !i.fluid && !i.boxes.is_empty()) {
        y += 1;
    }
    [x, y, z]
}

#[derive(Clone, Copy)]
struct Node {
    at: [i32; 3],
    kind: Kind,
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
    /// It walks along rails now.
    railed: bool,
}
impl Finder<'_> {
    fn new<'a>(w: &'a dyn World, m: &'a Walker, from: [i32; 3], size: [i32; 2]) -> Finder<'a> {
        let railed = [0, 1].iter().any(|d| state(w, from[0], from[1] - d, from[2]) == Kind::Rail);
        Finder { w, m, nodes: Vec::with_capacity(256), grid: Grid::around(from), size, railed }
    }
    fn block(&mut self, x: i32, y: i32, z: i32) -> Kind {
        let Some(i) = self.grid.at([x, y, z]) else { return Kind::Blocked };
        if self.grid.ways[i] == UNKNOWN {
            self.grid.touched.push(i as u32);
            self.grid.ways[i] = state(self.w, x, y, z) as u8;
        }
        KINDS[self.grid.ways[i] as usize]
    }
    /// `getPathTypeOfMob`: the worst of what its box would touch.
    fn kind(&mut self, x: i32, y: i32, z: i32) -> Kind {
        let Some(cell) = self.grid.at([x, y, z]) else { return Kind::Blocked };
        if self.grid.kinds[cell] != UNKNOWN {
            return KINDS[self.grid.kinds[cell] as usize];
        }
        let (doors, railed) = (self.m.doors, self.railed);
        let own = |k: Kind| match k {
            Kind::Door if doors => Kind::DoorShut,
            Kind::Rail if !railed => Kind::RailAcross,
            k => k,
        };
        let first = kind_by(&mut |x, y, z| self.block(x, y, z), x, y, z);
        let mut met = 1u32 << own(first) as u32;
        for dx in 0..self.size[0] {
            for dy in 0..self.size[1] {
                for dz in 0..self.size[0] {
                    if dx + dy + dz != 0 {
                        met |= 1 << own(kind_by(&mut |x, y, z| self.block(x, y, z), x + dx, y + dy, z + dz)) as u32;
                    }
                }
            }
        }
        let k = self.worst(met, first);
        self.grid.touched.push(cell as u32);
        self.grid.kinds[cell] = k as u8;
        k
    }
    fn worst(&self, met: u32, first: Kind) -> Kind {
        let has = |k: Kind| met >> k as u32 & 1 != 0;
        if met.is_power_of_two() {
            return KINDS[met.trailing_zeros() as usize];
        }
        if let Some(k) = [Kind::Fence, Kind::RailAcross].into_iter().find(|k| has(*k)) {
            return k;
        }
        let c = &self.m.costs;
        let (mut worst, mut highest) = (Kind::Blocked, c.of(Kind::Blocked));
        for k in KINDS.into_iter().filter(|k| has(*k)) {
            if c.of(k) < 0.0 {
                return k;
            }
            if c.of(k) >= highest {
                (worst, highest) = (k, c.of(k));
            }
        }
        if self.size[0] > 1 {
            if c.of(first) < highest && c.of(Kind::Beside) < highest { Kind::Beside } else { worst }
        } else if first == Kind::Open && worst != Kind::Open && highest == 0.0 {
            Kind::Open
        } else {
            worst
        }
    }
    fn node(&mut self, at: [i32; 3], kind: Kind, cost: f32) -> u32 {
        // Only blocks with a kind of their own are asked for, and those lie on the grid.
        let cell = self.grid.at(at).unwrap_or(0);
        let i = self.grid.nodes[cell] as u32;
        if i == u16::MAX as u32 {
            self.grid.touched.push(cell as u32);
            self.grid.nodes[cell] = self.nodes.len() as u16;
            self.nodes.push(Node { at, kind, cost: cost.max(0.0), g: 0.0, h: 0.0, walked: 0.0, from: u32::MAX, closed: false, open: false });
            return self.nodes.len() as u32 - 1;
        }
        let n = &mut self.nodes[i as usize];
        (n.kind, n.cost) = (kind, n.cost.max(cost));
        i
    }
    /// `getBlockedNode`.
    fn blocked(&mut self, at: [i32; 3]) -> Option<u32> {
        self.grid.at(at)?;
        let i = self.node(at, Kind::Blocked, 0.0);
        self.nodes[i as usize].cost = -1.0;
        Some(i)
    }
    /// `getFloorLevel` for whoever floats: the middle of the water.
    fn level(&mut self, x: i32, y: i32, z: i32) -> f64 {
        if self.m.floats && self.block(x, y, z) == Kind::Water { y as f64 + 0.5 } else { floor(self.w, x, y, z) }
    }
    /// `findAcceptedNode`: where a step to this column ends, up a block or down a drop. `d` is the way it goes, `here`
    /// what it stands in.
    fn accept(&mut self, [x, y, z]: [i32; 3], jump: bool, height: f64, d: (i32, i32), here: Kind) -> Option<u32> {
        self.grid.at([x, y, z])?;
        let own = self.level(x, y, z);
        if own - height > 1.125 {
            return None;
        }
        // On a wall or a fence one stands half a block higher than anywhere else. The game does not look whether there is
        // room for that, and its villagers get caught under eaves.
        if own > y as f64 && !self.fits([x as f64 + 0.5, own, z as f64 + 0.5]) {
            return None;
        }
        let part = |k: Kind| matches!(k, Kind::Fence | Kind::Door | Kind::Doorway);
        let k = self.kind(x, y, z);
        let c = self.m.costs.of(k);
        let mut best = (c >= 0.0).then(|| self.node([x, y, z], k, c));
        if part(here) && best.is_some() && !self.reaches([x, y, z]) {
            best = None;
        }
        if k == Kind::Walkable {
            return best;
        }
        if best.is_none() && jump && !matches!(k, Kind::Fence | Kind::RailAcross | Kind::Trap | Kind::Snow) {
            // `tryJumpOn`: there has to be room over its head as well.
            let up = self.accept([x, y + 1, z], false, height, d, here)?;
            let n = self.nodes[up as usize];
            if self.m.width >= 1.0 || !matches!(n.kind, Kind::Open | Kind::Walkable) {
                return Some(up);
            }
            let r = self.m.width as f64 / 2.0;
            let from = [(x - d.0) as f64 + 0.5, (z - d.1) as f64 + 0.5];
            let (low, high) = (self.level(x - d.0, y + 1, z - d.1) + 0.001, self.m.height as f64 + self.level(n.at[0], n.at[1], n.at[2]) - 0.002);
            return clear(self.w, [from[0] - r, low, from[1] - r, from[0] + r, high, from[1] + r]).then_some(up);
        }
        if k == Kind::Water && !self.m.floats {
            for cy in (self.w.heights().0 + 1..y).rev() {
                if self.kind(x, cy, z) != Kind::Water {
                    break;
                }
                best = Some(self.node([x, cy, z], Kind::Water, c));
            }
        } else if k == Kind::Open {
            for cy in (self.w.heights().0..y).rev() {
                if y - cy > self.m.drop {
                    return self.blocked([x, cy, z]);
                }
                let k = self.kind(x, cy, z);
                if k != Kind::Open {
                    let c = self.m.costs.of(k);
                    return if c >= 0.0 { Some(self.node([x, cy, z], k, c)) } else { self.blocked([x, cy, z]) };
                }
            }
            return self.blocked([x, y, z]);
        } else if part(k) && best.is_none() {
            // `getClosedNode`.
            let i = self.node([x, y, z], k, 0.0);
            let n = &mut self.nodes[i as usize];
            (n.closed, n.cost) = (true, -1.0);
            return Some(i);
        }
        best
    }
    /// Whether it has room with its feet there.
    fn fits(&self, at: [f64; 3]) -> bool {
        let r = self.m.width as f64 / 2.0;
        clear(self.w, [at[0] - r, at[1] + 0.001, at[2] - r, at[0] + r, at[1] + self.m.height as f64 - 0.001, at[2] + r])
    }
    /// `canReachWithoutCollision`: out of a doorway or from beside a post.
    fn reaches(&self, to: [i32; 3]) -> bool {
        let (r, h, at) = (self.m.width as f64 / 2.0, self.m.height as f64, self.m.at);
        let d = [to[0] as f64 - at[0] + r, to[1] as f64 - at[1] + h / 2.0, to[2] as f64 - at[2] + r];
        let long = d.iter().map(|v| v * v).sum::<f64>().sqrt();
        let n = (long / ((4.0 * r + h) / 3.0)).ceil().max(1.0) as i32;
        (1..=n).all(|i| {
            let k = i as f64 / n as f64;
            clear(self.w, [at[0] - r + d[0] * k, at[1] + d[1] * k, at[2] - r + d[2] * k, at[0] + r + d[0] * k, at[1] + h + d[1] * k, at[2] + r + d[2] * k])
        })
    }
    /// `isDiagonalValid`: whether there is room between the two sides.
    fn corner(&self, y: i32, a: Option<u32>, b: Option<u32>) -> bool {
        let (Some(a), Some(b)) = (a.map(|i| self.nodes[i as usize]), b.map(|i| self.nodes[i as usize])) else { return false };
        if a.at[1] > y || b.at[1] > y || a.kind == Kind::DoorShut || b.kind == Kind::DoorShut || self.m.width > 1.0 && (a.cost > 0.0 || b.cost > 0.0) {
            return false;
        }
        let posts = a.kind == Kind::Fence && b.kind == Kind::Fence && self.m.width < 0.5;
        [a, b].iter().all(|n| n.at[1] < y || n.cost >= 0.0 || posts)
    }
    fn start(&mut self) -> [i32; 3] {
        let p = self.m.at;
        let [x, z] = [p[0], p[2]].map(|v| v.floor() as i32);
        let mut y = p[1].floor() as i32;
        if self.m.floats && self.block(x, y, z) == Kind::Water {
            while self.block(x, y + 1, z) == Kind::Water {
                y += 1;
            }
        } else if self.m.on_ground {
            y = (p[1] + 0.5).floor() as i32;
        } else {
            while y > self.w.heights().0 && matches!(self.block(x, y - 1, z), Kind::Open | Kind::Water) {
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
    let mut f = Finder::new(w, m, feet, size);
    let distance = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| ((a[i] - b[i]) as f32).powi(2)).sum::<f32>().sqrt();
    let blocks = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<i32>();
    let begin = f.start();
    let kind = f.kind(begin[0], begin[1], begin[2]);
    let first = f.node(begin, kind, 0.0);
    f.nodes[first as usize].cost = m.costs.of(kind);
    let mut heap = BinaryHeap::from([Open(0.0, first)]);
    f.nodes[first as usize].open = true;
    f.nodes[first as usize].h = distance(begin, to);
    let (mut best, mut best_h, mut reached) = (first, distance(begin, to), false);
    // Whoever is on a wall has to leave it at that height.
    let high = m.on_ground && f.block(feet[0], (m.at[1] - 1.0).floor() as i32, feet[2]) == Kind::Fence;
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
        let (above, here) = (f.kind(x, y + 1, z), f.kind(x, y, z));
        let jump = f.m.costs.of(above) >= 0.0 && here != Kind::Sticky;
        let height = f.level(x, y, z);
        // `Direction.Plane.HORIZONTAL`; the diagonals need both their sides clear.
        const STEPS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
        let sides: [Option<u32>; 4] = std::array::from_fn(|d| f.accept([x + STEPS[d].0, y, z + STEPS[d].1], jump, height, STEPS[d], here));
        let mut next = [None; 8];
        for d in 0..4 {
            let e = (d + 1) % 4;
            next[d] = sides[d].filter(|s| f.nodes[*s as usize].cost >= 0.0 || n.cost < 0.0);
            if f.corner(y, sides[d], sides[e]) {
                next[4 + d] = f.accept([x + STEPS[d].0 + STEPS[e].0, y, z + STEPS[d].1 + STEPS[e].1], jump, height, STEPS[d], here).filter(|s| {
                    let s = &f.nodes[*s as usize];
                    s.kind != Kind::DoorShut && s.cost >= 0.0
                });
            }
        }
        for j in next.into_iter().flatten() {
            if high && i == first && !(1..=4).all(|k| {
                let ([ax, _, az], [bx, _, bz]) = (m.at, f.nodes[j as usize].at);
                let part = k as f64 / 4.0;
                f.fits([ax + (bx as f64 + 0.5 - ax) * part, m.at[1], az + (bz as f64 + 0.5 - az) * part])
            }) {
                continue;
            }
            let to_next = distance(n.at, f.nodes[j as usize].at);
            let t = &mut f.nodes[j as usize];
            if t.closed {
                continue;
            }
            let (walked, g) = (n.walked + to_next, n.g + to_next + t.cost.max(0.0));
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
    Some(Path { nodes, next: 0, reached, cost: seen })
}

/// The way of those that swim or fly, through blocks on every side: `SwimNodeEvaluator`, `FlyNodeEvaluator` and
/// `AmphibiousNodeEvaluator`.
pub fn float(w: &dyn World, m: &Walker, medium: Medium, to: [i32; 3], reach: i32, range: f32, most: usize) -> Option<Path> {
    let from = [m.at[0].floor() as i32, (m.at[1] + if medium == Medium::Both { 0.5 } else { 0.0 }).floor() as i32, m.at[2].floor() as i32];
    let wet = state(w, from[0], from[1], from[2]) == Kind::Water;
    let middle = |p: [i32; 3]| p.map(|v| v as f64 + 0.5);
    // Mostly nothing is in the way.
    if open_between(w, middle(from), middle(to), medium, wet) {
        return Some(Path { nodes: vec![from, to], next: 1, reached: true, cost: 1 });
    }
    let tall = (m.height + 0.99).floor().max(1.0) as i32;
    let mut f = Finder::new(w, m, from, [1, tall]);
    let distance = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| ((a[i] - b[i]) as f32).powi(2)).sum::<f32>().sqrt();
    let blocks = |a: [i32; 3], b: [i32; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<i32>();
    let fits = |f: &mut Finder, p: [i32; 3]| {
        (0..tall).all(|y| {
            let k = f.block(p[0], p[1] + y, p[2]);
            if y == 0 { medium.takes(k, || f.block(p[0], p[1] - 1, p[2])) } else { matches!(k, Kind::Open | Kind::Water) && (medium != Medium::Air || k == Kind::Open) }
        })
    };
    let first = f.node(from, Kind::Open, 0.0);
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
            let j = f.node(p, Kind::Open, 0.0);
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
    (nodes.len() > 1).then_some(Path { nodes, next: 1, reached, cost: seen })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::tests::Field;
    fn walker(at: [f64; 3]) -> Walker {
        Walker { at, width: 0.6, height: 1.95, on_ground: true, floats: true, costs: Costs::default(), drop: 3, doors: false }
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
    fn a_floor_of_magma_is_gone_round() {
        let mut w = Field::new();
        (-6..=6).for_each(|z| (4..6).for_each(|x| w.put([x, 63, z], "magma_block")));
        let from = [0.5, 64.0, 0.5];
        let crosses = |p: &Path| p.nodes.iter().any(|n| (4..6).contains(&n[0]) && n[2].abs() <= 6);
        let cow = Walker { costs: Costs::default().with(Kind::Fire, -1.0).with(Kind::NearFire, 16.0), ..walker(from) };
        let p = find(&w, &cow, [9, 64, 0], 0, 48.0, 768).unwrap();
        assert!(p.reached && !crosses(&p), "{:?}", p.nodes);
        // Whom fire does not harm goes straight on.
        let warden = Walker { costs: Costs::default().with(Kind::Fire, 0.0).with(Kind::NearFire, 0.0), ..walker(from) };
        assert!(crosses(&find(&w, &warden, [9, 64, 0], 0, 48.0, 768).unwrap()));
    }
    #[test]
    fn nobody_goes_over_a_wall_under_an_eave_or_stays_on_it() {
        // Up a step, over a post beside it and down again would be the shortest; over the post there is less than two blocks.
        let mut w = Field::new();
        w.put([1, 64, 0], "stone");
        w.put([2, 64, 0], "oak_fence[east=false,north=false,south=false,west=false]");
        let over = |w: &Field| {
            let p = find(w, &Walker { at: [1.5, 65.0, 0.5], ..walker([1.5, 65.0, 0.5]) }, [3, 64, 0], 0, 48.0, 768).unwrap();
            assert!(p.reached);
            p.nodes.contains(&[2, 65, 0])
        };
        assert!(over(&w));
        w.put([2, 67, 0], "stone");
        assert!(!over(&w));
        // One who was pushed up there and stands against a block at the height of the head goes another way down.
        w.put([3, 67, 0], "stone");
        w.set.remove(&[2, 67, 0]);
        let p = find(&w, &walker([2.2, 65.5, 0.5]), [3, 64, 0], 0, 48.0, 768).unwrap();
        assert!(p.reached && p.nodes[1][0] != 3, "{:?}", p.nodes);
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
