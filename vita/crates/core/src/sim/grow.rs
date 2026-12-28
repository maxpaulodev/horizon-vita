//! What happens by itself: grass and crops, saplings, fields, fire, and leaves that have lost their tree.
use super::*;

/// Columns around the player in which things grow, and how far up and down.
const AROUND: i32 = 3;
const TALL: i32 = 40;

impl Sim {
    /// As many blocks a tick as the game's three to each section.
    pub(super) fn grow(&mut self, land: &mut dyn Land) {
        if self.still {
            return;
        }
        let me = self.player.pos.map(|v| v.floor() as i32);
        let mut found = Vec::new();
        for x in -AROUND..=AROUND {
            for z in -AROUND..=AROUND {
                let corner = [((me[0] >> 4) + x) << 4, me[1] - TALL, ((me[2] >> 4) + z) << 4];
                let places: [[i32; 3]; (2 * TALL * 3 / 16) as usize] = std::array::from_fn(|_| {
                    let r = self.random.int(i32::MAX);
                    [corner[0] + (r & 15), corner[1] + (r >> 8) % (2 * TALL), corner[2] + (r >> 4 & 15)]
                });
                let lives = &land.blocks().lives;
                land.probe(&places, &mut |p, id| {
                    if lives[id as usize] {
                        found.push((p, id));
                    }
                });
            }
        }
        for (p, id) in found {
            self.live_on(land, p, id);
        }
        // Two leaves a tick.
        for _ in 0..2 {
            let n = self.bare.len();
            if n == 0 || self.random.int(10) != 0 {
                break;
            }
            let i = self.random.int(n.min(64) as i32) as usize;
            let Some(&p) = self.bare.iter().nth(i) else { break };
            self.bare.remove(&p);
            if land.info(p[0], p[1], p[2]).is_some_and(|i| i.kind == Kind::Leaves) && !held_up(land.world(), p) {
                self.shatter(land, p, self.survival);
            }
        }
    }

    pub(super) fn live_on(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16) {
        let up = [p[0], p[1] + 1, p[2]];
        let bright = |land: &dyn Land, p: [i32; 3]| {
            let (sky, block) = land.light(p[0], p[1], p[2]);
            sky.max(block) >= 9
        };
        let kind = land.blocks().get(id).kind;
        let covered = |land: &dyn Land, p: [i32; 3]| land.info(p[0], p[1] + 1, p[2]).is_some_and(|i| i.opaque || i.fluid);
        match kind {
            Kind::Crop | Kind::Stem => {
                if bright(land, p) {
                    let f = fertility(land.world(), p, id);
                    if self.random.int((25.0 / f) as i32 + 1) == 0 && !(land.blocks().get(id).block == "beetroots" && self.random.int(3) == 0) {
                        self.older(land, p, id, 1);
                    }
                }
            }
            Kind::Berry => {
                if bright(land, up) && self.random.int(5) == 0 {
                    self.older(land, p, id, 1);
                }
            }
            Kind::Sapling => {
                if bright(land, up) && self.random.int(14) == 0 {
                    self.sprout(land, p, id);
                }
            }
            Kind::Farmland => {
                let near = (0..2).any(|y| (-4..=4).any(|x| (-4..=4).any(|z| land.info(p[0] + x, p[1] + y, p[2] + z).is_some_and(|i| i.fluid && !i.lava)))) || self.rains_at(land.world(), up);
                let wet = land.blocks().property(id, "moisture") == Some("7");
                if near != wet {
                    // Seven steps in the game; here one that takes as long.
                    if near || self.random.int(7) == 0 {
                        let new = land.blocks().alter(id, &[("moisture", if near { "7" } else { "0" })]);
                        self.change(land, p, new.unwrap_or(id));
                    }
                } else if !wet && !land.info(up[0], up[1], up[2]).is_some_and(|i| matches!(i.kind, Kind::Crop | Kind::Stem)) {
                    let dirt = land.blocks().dirt;
                    self.change(land, p, dirt);
                }
            }
            Kind::Cane | Kind::Cactus => {
                let high = (1..4).take_while(|d| land.info(p[0], p[1] - d, p[2]).is_some_and(|i| i.kind == kind)).count();
                if high < 2 && land.block(up[0], up[1], up[2]) == Some(0) && self.random.int(16) == 0 {
                    self.change(land, up, id);
                }
            }
            Kind::Fire => self.burn(land, p),
            _ => {
                // Grass.
                if covered(land, p) {
                    let dirt = land.blocks().dirt;
                    self.change(land, p, dirt);
                } else if bright(land, up) {
                    for _ in 0..4 {
                        let q = [p[0] + self.random.int(3) - 1, p[1] + self.random.int(5) - 3, p[2] + self.random.int(3) - 1];
                        if land.block(q[0], q[1], q[2]) == Some(land.blocks().dirt) && !covered(land, q) {
                            self.change(land, q, id);
                        }
                    }
                }
            }
        }
    }

    /// Lets a crop age. A full-grown stem has its fruit instead.
    fn older(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16, by: i32) -> bool {
        let b = land.blocks();
        let i = b.get(id);
        let age: i32 = b.property(id, "age").and_then(|a| a.parse().ok()).unwrap_or(0);
        let last = match i.kind {
            Kind::Berry => 3,
            _ if i.block == "beetroots" => 3,
            _ => 7,
        };
        if age < last {
            let new = b.alter(id, &[("age", &(age + by).min(last).to_string())]);
            self.change(land, p, new.unwrap_or(id));
            return true;
        }
        if i.kind == Kind::Stem {
            let fruit = b.item(i.block.trim_end_matches("_stem"));
            let d = 2 + self.random.int(4) as usize;
            let q = place::beside(p, d);
            let grown = (2..6).any(|d| { let q = place::beside(p, d); land.block(q[0], q[1], q[2]) == fruit });
            let soil = land.info(q[0], q[1] - 1, q[2]).is_some_and(|i| i.kind == Kind::Farmland || matches!(i.block, "dirt" | "grass_block"));
            if let (Some(f), false, true, Some(0)) = (fruit, grown, soil, land.block(q[0], q[1], q[2])) {
                self.change(land, q, f);
            }
        }
        false
    }

    /// Bone meal. Returns whether it was of use.
    pub(super) fn nourish(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16) -> bool {
        let i = land.blocks().get(id);
        match i.kind {
            Kind::Crop | Kind::Stem => {
                let by = if i.block == "beetroots" { 1 } else { 2 + self.random.int(4) };
                self.older(land, p, id, by)
            }
            Kind::Berry => self.older(land, p, id, 1),
            Kind::Sapling => {
                if self.random.int(100) < 45 {
                    self.sprout(land, p, id);
                }
                true
            }
            Kind::Tall => {
                let item = land.blocks().item(&i.block);
                if let Some(item) = item.filter(|_| !matches!(i.block, "tall_grass" | "large_fern")) {
                    self.drop(Stack::new(item, 1), middle(p));
                }
                item.is_some()
            }
            _ if i.block == "grass_block" => {
                let grass = land.blocks().item("short_grass");
                let flowers: Vec<u16> = ["dandelion", "poppy", "azure_bluet", "oxeye_daisy", "cornflower"].iter().filter_map(|n| land.blocks().item(n)).collect();
                for n in 0..64 {
                    let mut q = [p[0], p[1] + 1, p[2]];
                    for _ in 0..n / 16 {
                        q = [q[0] + self.random.int(3) - 1, q[1] + (self.random.int(3) - 1) * self.random.int(3) / 2, q[2] + self.random.int(3) - 1];
                    }
                    if land.block(q[0], q[1], q[2]) == Some(0) && land.block(q[0], q[1] - 1, q[2]) == Some(id) {
                        let plant = if self.random.int(8) == 0 && !flowers.is_empty() { Some(flowers[self.random.int(flowers.len() as i32) as usize]) } else { grass };
                        if let Some(plant) = plant {
                            self.change(land, q, plant);
                        }
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// Grows a tree from a sapling, where there is room for it.
    pub(super) fn sprout(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16) {
        let b = land.blocks();
        let name = b.get(id).block;
        let wood = match name {
            "azalea" | "flowering_azalea" => "oak",
            n => n.trim_end_matches("_sapling"),
        };
        let log = b.state(&format!("{wood}_log[axis=y]")).or_else(|| b.item(&format!("{wood}_log")));
        let (Some(log), Some(leaf)) = (log, b.item(&if name.contains("azalea") { "azalea_leaves".into() } else { format!("{wood}_leaves") })) else { return };
        // Dark oaks grow only from four, and so does a pale one.
        let thick = matches!(wood, "dark_oak" | "pale_oak");
        let mut base = p;
        if thick {
            let four = |q: [i32; 3]| (0..4).all(|i| land.block(q[0] + (i & 1), q[1], q[2] + (i >> 1)) == Some(id));
            match (0..4).map(|i| [p[0] - (i & 1), p[1], p[2] - (i >> 1)]).find(|q| four(*q)) {
                Some(q) => base = q,
                None => return,
            }
        }
        let r = &mut self.random;
        let high = match wood {
            "spruce" => 6 + r.int(4),
            "birch" => 5 + r.int(3),
            "jungle" => 4 + r.int(9),
            "dark_oak" | "pale_oak" => 6 + r.int(3),
            "acacia" | "cherry" => 5 + r.int(3),
            _ => 4 + r.int(3),
        };
        let trunk: Vec<[i32; 2]> = if thick { vec![[0, 0], [1, 0], [0, 1], [1, 1]] } else { vec![[0, 0]] };
        let free = |land: &dyn Land, q: [i32; 3]| land.info(q[0], q[1], q[2]).is_some_and(|i| i.gives_way && !i.fluid || i.boxes.is_empty() && !i.fluid || i.kind == Kind::Leaves);
        if base[1] + high + 2 > land.heights().1 || !trunk.iter().all(|t| (1..=high + 1).all(|y| free(land, [base[0] + t[0], base[1] + y, base[2] + t[1]]))) {
            return;
        }
        // Rows of leaves: height, reach, and whether their corners stay.
        let mut rows: Vec<(i32, i32, i32)> = Vec::new();
        match wood {
            "spruce" => {
                let (mut now, mut most, mut least) = (self.random.int(2), 1, 0);
                let widest = 2 + self.random.int(2);
                for y in (1 + self.random.int(2)..=high + 1).rev() {
                    rows.push((y, now, 0));
                    if now >= most {
                        (now, least, most) = (least, 1, (most + 1).min(widest));
                    } else {
                        now += 1;
                    }
                }
            }
            "acacia" => rows.extend([(high, 3, 0), (high + 1, 2, 0)]),
            "dark_oak" | "pale_oak" => rows.extend([(high - 1, 3, 0), (high, 3, 0), (high + 1, 2, 0)]),
            "cherry" => rows.extend([(high - 2, 3, 50), (high - 1, 4, 0), (high, 4, 0), (high + 1, 3, 0), (high + 2, 1, 0)]),
            _ => rows.extend((0..4).map(|i| (high - i, 1 + (i > 1) as i32, if i == 0 { 0 } else { 50 }))),
        }
        for t in &trunk {
            let q = [base[0] + t[0], base[1] - 1, base[2] + t[1]];
            if land.blocks().get(land.block(q[0], q[1], q[2]).unwrap_or(0)).block == "grass_block" {
                let dirt = land.blocks().dirt;
                self.change(land, q, dirt);
            }
        }
        for (y, reach, corners) in rows {
            let wide = thick as i32;
            for x in -reach..=reach + wide {
                for z in -reach..=reach + wide {
                    let corner = (x == -reach || x == reach + wide) && (z == -reach || z == reach + wide) && reach > 0;
                    if corner && self.random.int(100) >= corners {
                        continue;
                    }
                    let q = [base[0] + x, base[1] + y, base[2] + z];
                    self.rising.push_back((q, leaf));
                }
            }
        }
        // The trunk first; its foot at once, so that the sapling is gone.
        for t in &trunk {
            self.change(land, [base[0] + t[0], base[1], base[2] + t[1]], log);
            for y in (1..high).rev() {
                self.rising.push_front(([base[0] + t[0], base[1] + y, base[2] + t[1]], log));
            }
        }
    }

    /// Leaves around a log that was felled.
    pub(super) fn bare_around(&mut self, w: &dyn World, p: [i32; 3]) {
        if self.still {
            return;
        }
        for x in -5..=5 {
            for y in -4..=6 {
                for z in -5..=5 {
                    let q = [p[0] + x, p[1] + y, p[2] + z];
                    if w.info(q[0], q[1], q[2]).is_some_and(|i| i.kind == Kind::Leaves) {
                        self.bare.insert(q);
                    }
                }
            }
        }
    }

    /// A step of `FireBlock.tick`: it eats what is beside it, spreads, and dies.
    pub(super) fn burn(&mut self, land: &mut dyn Land, p: [i32; 3]) {
        let Some(id) = land.block(p[0], p[1], p[2]) else { return };
        if !place::stands(land.world(), p, id) {
            self.change(land, p, 0);
            return;
        }
        if self.rains_at(land.world(), p) && self.random.int(4) == 0 {
            self.change(land, p, 0);
            self.say("block.fire.extinguish", middle(p), 0.5, 2.6);
            return;
        }
        // The first look only sets the time of the next.
        if !self.ticks.is_multiple_of(32) {
            self.later.insert((self.ticks.next_multiple_of(32), p));
            return;
        }
        let below = land.info(p[0], p[1] - 1, p[2]).map(|i| i.block).unwrap_or_default();
        let mut fed = matches!(below, "netherrack" | "magma_block" | "soul_sand" | "soul_soil");
        for d in 0..6 {
            let q = place::beside(p, d);
            let Some(i) = land.info(q[0], q[1], q[2]) else { continue };
            if i.kind == Kind::Tnt {
                self.prime(land, q, 80);
            } else if place::burns(&i.block) {
                fed = true;
                if self.random.int(6) == 0 {
                    let next = if self.random.int(2) == 0 { id } else { 0 };
                    self.change(land, q, next);
                }
            }
        }
        for _ in 0..4 {
            let q = [p[0] + self.random.int(3) - 1, p[1] + self.random.int(4) - 1, p[2] + self.random.int(3) - 1];
            let fuel = (0..6).any(|d| { let n = place::beside(q, d); land.info(n[0], n[1], n[2]).is_some_and(|i| place::burns(&i.block)) });
            if land.block(q[0], q[1], q[2]) == Some(0) && fuel && self.random.int(4) == 0 {
                self.change(land, q, id);
            }
        }
        if !fed && self.random.int(3) == 0 {
            self.change(land, p, 0);
        } else {
            self.later.insert((self.ticks + 32, p));
        }
    }
    /// How TNT leaps up when it is lit.
    pub(super) fn primed(&mut self) -> Vec3 {
        let a = self.random.float() * std::f32::consts::TAU;
        [-a.sin() * 0.02, 0.2, -a.cos() * 0.02]
    }
    /// Turns TNT loose.
    pub(super) fn prime(&mut self, land: &mut dyn Land, p: [i32; 3], fuse: i32) {
        let Some(id) = land.block(p[0], p[1], p[2]).filter(|&b| b != 0) else { return };
        self.change(land, p, 0);
        let at = [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5];
        let velocity = self.primed();
        self.falling.push(Falling { id, at, last: at, velocity, fuse: Some(fuse) });
        self.say("entity.tnt.primed", at, 1.0, 1.0);
    }
}

/// `CropBlock.getGrowthSpeed`.
fn fertility(w: &dyn World, p: [i32; 3], id: u16) -> f32 {
    let mut f = 1.0;
    for x in -1..=1 {
        for z in -1..=1 {
            let q = [p[0] + x, p[1] - 1, p[2] + z];
            let field = w.block(q[0], q[1], q[2]).filter(|&b| w.blocks().get(b).kind == Kind::Farmland);
            let g = field.map_or(0.0, |b| if w.blocks().property(b, "moisture") == Some("7") { 3.0 } else { 1.0 });
            f += if x == 0 && z == 0 { g } else { g / 4.0 };
        }
    }
    let crop = &w.blocks().get(id).block;
    let same = |x: i32, z: i32| w.info(p[0] + x, p[1], p[2] + z).is_some_and(|i| i.block == *crop);
    let (row, column) = (same(-1, 0) || same(1, 0), same(0, -1) || same(0, 1));
    if row && column || !row && !column && [(-1, -1), (1, -1), (1, 1), (-1, 1)].iter().any(|&(x, z)| same(x, z)) { f / 2.0 } else { f }
}
/// Whether leaves hang on a log, over at most six others.
fn held_up(w: &dyn World, p: [i32; 3]) -> bool {
    let mut seen = std::collections::HashSet::from([p]);
    let mut edge = vec![p];
    for _ in 0..6 {
        let mut next = Vec::new();
        for q in edge {
            for d in 0..6 {
                let n = place::beside(q, d);
                let Some(i) = w.info(n[0], n[1], n[2]) else { return true };
                if i.block.ends_with("_log") || i.block.ends_with("_wood") || i.block.ends_with("_stem") {
                    return true;
                }
                if i.kind == Kind::Leaves && seen.insert(n) {
                    next.push(n);
                }
            }
        }
        edge = next;
    }
    false
}
