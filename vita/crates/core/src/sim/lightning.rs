//! Lightning (`LightningBolt`): what it strikes, sets on fire and changes.
use super::*;
use crate::mobs::flag;

/// A bolt that is still seen: where, how old, and what its zigzag is made from.
#[derive(Clone, Copy, Debug)]
pub struct Bolt {
    pub at: [f64; 3],
    pub age: i32,
    pub seed: u64,
}

impl Sim {
    /// `ServerLevel.tickThunder`: where one comes down that comes down there. A rod within 128 blocks draws it, or
    /// whoever stands close by under the open sky.
    pub(super) fn thunder(&mut self, land: &mut dyn Land, x: i32, z: i32) {
        let Some((y, _, _)) = land.skyline(x, z, &|b| b == 0) else { return };
        let mut at = [x as f64 + 0.5, y as f64 + 1.0, z as f64 + 0.5];
        let open = |p: [f64; 3]| land.light(p[0].floor() as i32, (p[1] + 1.0).floor() as i32, p[2].floor() as i32).0 == 15;
        let near = |p: [f64; 3]| (p[0] - at[0]).abs() < 3.5 && (p[2] - at[2]).abs() < 3.5;
        let mut all: Vec<[f64; 3]> = self.mobs.iter().filter(|m| m.alive() && near(m.at) && open(m.at)).map(|m| m.at).collect();
        if near(self.player.pos) && open(self.player.pos) && !self.dead() {
            all.push(self.player.pos);
        }
        if let Some(rod) = self.rods.iter().find(|r| (r[0] - x).abs().max((r[2] - z).abs()) <= 128 && land.info(r[0], r[1], r[2]).is_some_and(|i| i.block.ends_with("lightning_rod"))) {
            at = [rod[0] as f64 + 0.5, rod[1] as f64 + 1.0, rod[2] as f64 + 0.5];
        } else if !all.is_empty() {
            at = all[self.random.int(all.len() as i32) as usize];
        }
        self.strike_lightning(land, at);
    }
    pub(super) fn strike_lightning(&mut self, land: &mut dyn Land, at: [f64; 3]) {
        self.weather.flash = 6;
        let seed = self.random.int(i32::MAX) as u64;
        self.bolts.push(Bolt { at, age: 0, seed });
        let (a, b) = (0.8 + self.random.float() * 0.2, 0.5 + self.random.float() * 0.2);
        // Heard all over.
        let eye = self.eye();
        let near: [f64; 3] = std::array::from_fn(|i| eye[i] + (at[i] - eye[i]) * 0.1);
        self.say("entity.lightning_bolt.thunder", near, 1.0, a);
        self.say("entity.lightning_bolt.impact", at, 2.0, b);
        let cell = [at[0].floor() as i32, (at[1] + 1e-6).floor() as i32, at[2].floor() as i32];
        let under = [cell[0], cell[1] - 1, cell[2]];
        let rod = land.info(under[0], under[1], under[2]).is_some_and(|i| i.block.ends_with("lightning_rod"));
        if rod {
            // `LightningRodBlock.onLightningStrike`.
            if let Some(id) = land.block(under[0], under[1], under[2]) && let Some(on) = land.blocks().alter(id, &[("powered", "true")]) {
                self.change(land, under, on);
                self.unpower.push((self.ticks + 8, under));
            }
        } else {
            // `spawnFire(4)` on normal difficulty.
            for i in 0..5 {
                let p = if i == 0 { cell } else { std::array::from_fn(|k| cell[k] + self.random.int(3) - 1) };
                if land.block(p[0], p[1], p[2]) == Some(0) && self.ruled() {
                    self.ignite(land, p);
                }
            }
        }
        // `clearCopperOnLightningStrike`: it takes the green off copper it runs through.
        let from = if rod { let f = land.blocks().property(land.block(under[0], under[1], under[2]).unwrap_or(0), "facing").unwrap_or("up").to_string(); let d = match f.as_str() { "down" => [0, 1, 0], "north" => [0, 0, 1], "south" => [0, 0, -1], "west" => [1, 0, 0], "east" => [-1, 0, 0], _ => [0, -1, 0] }; [under[0] + d[0], under[1] + d[1], under[2] + d[2]] } else { under };
        let clean = |s: &mut Self, land: &mut dyn Land, p: [i32; 3], whole: bool| {
            let Some(id) = land.block(p[0], p[1], p[2]) else { return false };
            let n = land.blocks().get(id).block;
            let Some(k) = ["exposed_", "weathered_", "oxidized_"].iter().position(|k| n.starts_with(k)) else { return n.contains("copper") && !n.starts_with("waxed_") && !n.ends_with("_ore") };
            let bare = n.split_once('_').map_or(n, |s| s.1);
            let to = if whole || k == 0 { if bare == "copper" { "copper_block".to_string() } else { bare.to_string() } } else { format!("{}{bare}", ["", "exposed_", "weathered_"][k]) };
            if let Some(new) = land.blocks().like(id, &to) {
                s.change(land, p, new);
            }
            true
        };
        if clean(self, land, from, true) {
            for _ in 0..3 + self.random.int(3) {
                let mut p = from;
                for _ in 0..1 + self.random.int(8) {
                    let q = std::array::from_fn(|k| p[k] + self.random.int(3) - 1);
                    if !clean(self, land, q, false) {
                        break;
                    }
                    p = q;
                }
            }
        }
        // `thunderHit` of all within three blocks, and six above.
        let hit = |p: [f64; 3], tall: f64| (p[0] - at[0]).abs() < 3.3 && (p[2] - at[2]).abs() < 3.3 && p[1] < at[1] + 9.0 && p[1] + tall > at[1] - 3.0;
        if hit(self.player.pos, 1.8) {
            self.fire = self.fire.max(160);
            self.harm(5.0, Cause::Touch);
        }
        let mut events = Vec::new();
        for m in self.mobs.iter_mut().filter(|m| m.alive()) {
            if !hit(m.at, m.height() as f64) {
                continue;
            }
            match m.species {
                Species::Creeper => m.set(flag::CHARGED, true),
                Species::Villager => {
                    m.becomes = Some(Species::Witch);
                    m.set(flag::KEEP, true);
                }
                Species::Pig => m.becomes = Species::by_name("zombified_piglin"),
                Species::Mooshroom => m.look ^= 1,
                Species::Turtle => m.health = 0.0,
                _ => {}
            }
            m.fire = m.fire.max(160);
            m.damage(5.0, None, None, &mut events);
        }
        self.carry_out(land, events);
    }
    /// The bolts fade, and rods go out again.
    pub(super) fn flicker(&mut self, land: &mut dyn Land) {
        self.bolts.iter_mut().for_each(|b| b.age += 1);
        self.bolts.retain(|b| b.age < 8);
        let due: Vec<[i32; 3]> = self.unpower.iter().filter(|u| u.0 <= self.ticks).map(|u| u.1).collect();
        self.unpower.retain(|u| u.0 > self.ticks);
        for p in due {
            if let Some(id) = land.block(p[0], p[1], p[2])
                && land.blocks().get(id).block.ends_with("lightning_rod")
                && let Some(off) = land.blocks().alter(id, &[("powered", "false")])
            {
                self.change(land, p, off);
            }
        }
    }
}
