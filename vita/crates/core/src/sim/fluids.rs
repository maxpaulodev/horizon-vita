//! Water and lava: `FlowingFluid`, ported from Horizon's `level/fluids.rs`.
use super::*;

/// How many are looked at in a tick.
const RUNS: usize = 40;
const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

/// One of the two, as seen in a world.
struct Fluid<'a> {
    w: &'a dyn World,
    ids: [u16; 9],
    lava: bool,
}
impl Fluid<'_> {
    fn source(&self, p: [i32; 3]) -> bool {
        self.w.block(p[0], p[1], p[2]) == Some(self.ids[8])
    }
    /// Whether it can be where this is.
    fn holds(&self, p: [i32; 3]) -> bool {
        p[1] >= self.w.heights().0 && self.w.info(p[0], p[1], p[2]).is_some_and(|i| i.boxes.is_empty() && !matches!(i.kind, Kind::Door | Kind::Ladder) && (!i.fluid || i.lava == self.lava))
    }
    /// How much each step takes off it.
    fn drop(&self) -> usize {
        1 + self.lava as usize
    }
    /// `getNewLiquid`: what a block gets from those around it.
    fn next(&self, p: [i32; 3]) -> u16 {
        let wet = |p: [i32; 3]| self.w.info(p[0], p[1], p[2]).filter(|i| i.fluid && i.lava == self.lava).map(|i| i.amount as usize);
        let (mut most, mut sources) = (0, 0);
        for d in SIDES {
            let n = [p[0] + d[0], p[1], p[2] + d[1]];
            most = most.max(wet(n).unwrap_or(0));
            sources += self.source(n) as i32;
        }
        let below = [p[0], p[1] - 1, p[2]];
        if !self.lava && sources >= 2 && (self.source(below) || self.w.info(below[0], below[1], below[2]).is_some_and(|i| i.solid())) {
            return self.ids[8];
        }
        if wet([p[0], p[1] + 1, p[2]]).is_some() {
            return self.ids[0];
        }
        if most > self.drop() { self.ids[most - self.drop()] } else { 0 }
    }
    /// `getSlopeDistance`: steps to the nearest way down, 1000 when there is none near.
    fn slope(&self, p: [i32; 3], back: [i32; 2], steps: i32) -> i32 {
        if self.holds([p[0], p[1] - 1, p[2]]) {
            return steps;
        }
        if steps >= if self.lava { 2 } else { 4 } {
            return 1000;
        }
        let ways = SIDES.iter().filter(|d| **d != back).filter_map(|d| {
            let n = [p[0] + d[0], p[1], p[2] + d[1]];
            (self.holds(n) && !self.source(n)).then(|| self.slope(n, [-d[0], -d[1]], steps + 1))
        });
        ways.min().unwrap_or(1000)
    }
}

impl Sim {
    /// Has a liquid run its next step: five ticks from now for water, thirty for lava, unless it is to already.
    pub(super) fn drip(&mut self, land: &dyn Land, p: [i32; 3], id: u16) {
        let lava = land.blocks().get(id).lava;
        if self.dripping.insert(p) {
            self.drips.insert((self.ticks + if lava { 30 } else { 5 }, p));
        }
    }
    /// Those whose time has come, the ones that waited longest first.
    pub(super) fn drips(&mut self, land: &mut dyn Land) {
        for _ in 0..RUNS {
            let Some(&first) = self.drips.first().filter(|d| d.0 <= self.ticks) else { break };
            self.drips.remove(&first);
            self.dripping.remove(&first.1);
            let p = first.1;
            if let Some(id) = land.block(p[0], p[1], p[2]).filter(|&b| b != 0 && land.blocks().get(b).fluid) {
                self.flow(land, p, id);
            }
        }
    }
    fn flow(&mut self, land: &mut dyn Land, p: [i32; 3], mut id: u16) {
        let lava = land.blocks().get(id).lava;
        let ids = if lava { land.blocks().lava } else { land.blocks().water };
        // Plants standing in water stay as they are, and a world without flowing water has none.
        if !ids.contains(&id) || ids.contains(&0) {
            return;
        }
        // `LiquidBlock.shouldSpreadLiquid`: lava that meets water turns to stone.
        if lava {
            let met = DIRS.iter().skip(1).any(|d| land.info(p[0] + d[0], p[1] + d[1], p[2] + d[2]).is_some_and(|i| i.fluid && !i.lava));
            if let (true, Some(stone)) = (met, land.blocks().item(if id == ids[8] { "obsidian" } else { "cobblestone" })) {
                self.change(land, p, stone);
                self.hiss(p);
                return;
            }
        }
        let fluid = |land: &dyn Land, f: &dyn Fn(&Fluid) -> u16| f(&Fluid { w: land.world(), ids, lava });
        if id != ids[8] {
            let new = fluid(land, &|f| f.next(p));
            if new != id {
                self.change(land, p, new);
                id = new;
            }
            if id == 0 {
                return;
            }
        }
        let info = land.blocks().get(id);
        let (amount, falling, source) = (info.amount as i32, info.falling, id == ids[8]);
        let f = Fluid { w: land.world(), ids, lava };
        let below = [p[0], p[1] - 1, p[2]];
        if lava && land.info(below[0], below[1], below[2]).is_some_and(|i| i.fluid && !i.lava) {
            if let Some(stone) = land.blocks().item("stone") {
                self.change(land, below, stone);
                self.hiss(below);
            }
            return;
        }
        if f.holds(below) && !f.source(below) {
            let new = f.next(below);
            let around = SIDES.iter().filter(|d| f.source([p[0] + d[0], p[1], p[2] + d[1]])).count();
            if land.info(below[0], below[1], below[2]).is_some_and(|i| !i.fluid) {
                self.pour(land, below, new);
            }
            if around < 3 {
                return;
            }
        } else if !source && land.info(below[0], below[1], below[2]).is_some_and(|i| i.fluid) {
            return;
        }
        let f = Fluid { w: land.world(), ids, lava };
        if if falling { 7 } else { amount - f.drop() as i32 } <= 0 {
            return;
        }
        // Toward the nearest way down.
        let mut best = 1000;
        let mut to = Vec::new();
        for d in SIDES {
            let n = [p[0] + d[0], p[1], p[2] + d[1]];
            if !f.holds(n) || f.source(n) {
                continue;
            }
            let far = f.slope(n, [-d[0], -d[1]], 0);
            if far < best {
                to.clear();
            }
            if far <= best {
                best = far;
                to.push(n);
            }
        }
        for n in to {
            if land.info(n[0], n[1], n[2]).is_some_and(|i| !i.fluid) {
                let new = fluid(land, &|f| f.next(n));
                self.pour(land, n, new);
            }
        }
    }
    pub(super) fn pour(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16) {
        if land.info(p[0], p[1], p[2]).is_some_and(|b| !b.fluid && !b.block.is_empty()) {
            self.shatter(land, p, self.survival);
        }
        self.change(land, p, id);
    }
    pub(super) fn hiss(&mut self, p: [i32; 3]) {
        let pitch = 2.6 + self.random.triangle() * 0.8;
        self.say("block.lava.extinguish", middle(p), 0.5, pitch);
        for _ in 0..8 {
            let at = [p[0] as f64 + self.random.double(), p[1] as f64 + 1.1, p[2] as f64 + self.random.double()];
            self.speck(Speck::Smoke, at, [0.0, 0.04, 0.0], 16, 0.3);
        }
    }
}
