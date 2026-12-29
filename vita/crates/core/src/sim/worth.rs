//! Experience: the orbs that bring it and the levels it makes (`ExperienceOrb`, `Player.giveExperiencePoints`).
use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orb {
    pub at: [f64; 3],
    pub last: [f64; 3],
    velocity: Vec3,
    pub worth: i32,
    pub age: i32,
    /// How many of the same there are in one, and which of forty kinds it joins (`canMerge`).
    count: i32,
    kind: u8,
    ticks: u32,
}
impl Orb {
    pub(super) fn push(&mut self, by: Vec3) {
        (0..3).for_each(|i| self.velocity[i] += by[i]);
    }
    /// Which of the eleven sizes it is.
    pub fn size(&self) -> usize {
        SIZES.iter().position(|&s| self.worth >= s).map_or(0, |i| 10 - i)
    }
}
/// What larger sums are split into.
const SIZES: [i32; 10] = [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3];

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Levels {
    pub level: i32,
    /// Of the way to the next.
    pub part: f32,
}
impl Levels {
    /// What the next level takes.
    fn needs(&self) -> i32 {
        match self.level {
            30.. => 112 + (self.level - 30) * 9,
            15.. => 37 + (self.level - 15) * 5,
            _ => 7 + self.level * 2,
        }
    }
    fn give(&mut self, points: i32) {
        self.part += points as f32 / self.needs() as f32;
        while self.part >= 1.0 {
            let over = (self.part - 1.0) * self.needs() as f32;
            self.level += 1;
            self.part = over / self.needs() as f32;
        }
    }
}

/// What mining a block brings, least and most: `DropExperienceBlock` and the spawner.
pub(super) fn of_block(block: &str) -> Option<(i32, i32)> {
    Some(match block.strip_prefix("deepslate_").unwrap_or(block) {
        "coal_ore" => (0, 2),
        "lapis_ore" => (2, 5),
        "redstone_ore" => (1, 5),
        "diamond_ore" | "emerald_ore" => (3, 7),
        "nether_quartz_ore" => (2, 5),
        "nether_gold_ore" => (0, 1),
        "sculk" => (1, 1),
        "sculk_sensor" | "sculk_shrieker" | "sculk_catalyst" => (5, 5),
        "spawner" => (15, 43),
        _ => return None,
    })
}

impl Sim {
    /// Lets orbs worth so much spring up.
    pub(super) fn reward(&mut self, mut worth: i32, at: [f64; 3]) {
        while worth > 0 {
            let part = SIZES.iter().copied().find(|&s| worth >= s).unwrap_or(1);
            worth -= part;
            // `tryMergeToExisting`.
            let kind = self.random.int(40) as u8;
            if let Some(o) = self.orbs.iter_mut().find(|o| o.kind == kind && o.worth == part && (0..3).all(|i| (o.at[i] + if i == 1 { 0.25 } else { 0.0 } - at[i]).abs() < 0.75)) {
                (o.count, o.age) = (o.count + 1, 0);
                continue;
            }
            if self.orbs.len() >= 64 {
                // There are enough to see: the last takes it in.
                if let Some(o) = self.orbs.last_mut() {
                    o.worth += part;
                }
                continue;
            }
            let velocity = [self.random.triangle() * 0.2, self.random.float() * 0.4, self.random.triangle() * 0.2];
            self.orbs.push(Orb { at, last: at, velocity, worth: part, age: 0, count: 1, kind, ticks: 0 });
        }
    }
    /// A sum with a fraction: the fraction is a chance for one more.
    pub(super) fn reward_part(&mut self, worth: f32, at: [f64; 3]) {
        let more = self.random.float() < worth.fract();
        self.reward(worth as i32 + more as i32, at);
    }
    /// All of a life's experience that is left behind.
    pub(super) fn forfeit(&mut self) {
        let worth = (self.levels.level * 7).min(100);
        self.levels = Levels::default();
        let at = self.player.pos;
        self.reward(worth, at);
    }

    /// `ExperienceOrb.repairPlayerItems`: what is worn and has `mending` is made whole first; what of the orb is left.
    fn mend(&mut self, mut worth: i32) -> i32 {
        loop {
            let b = &mut self.inventory;
            let held = b.held;
            let mut all: Vec<&mut Stack> = b.armor.iter_mut().chain([&mut b.off]).chain([&mut b.slots[held]]).filter(|s| s.worn > 0 && enchant::of(s, "mending") > 0).collect();
            if all.is_empty() || worth <= 0 {
                return worth;
            }
            let n = self.random.int(all.len() as i32) as usize;
            let s = &mut all[n];
            let by = (worth * 2).min(s.worn as i32);
            s.worn -= by as u16;
            worth -= (by + 1) / 2;
        }
    }
    pub(super) fn orbs(&mut self, w: &dyn World) {
        let me = self.player.pos;
        let middle = [me[0], me[1] + self.player.pose.eye() as f64 / 2.0, me[2]];
        let alive = !self.dead();
        self.picked = (self.picked - 1).max(0);
        let mut all = std::mem::take(&mut self.orbs);
        // `scanForMerges`.
        for i in 0..all.len() {
            all[i].ticks += 1;
            if all[i].count == 0 || all[i].ticks % 20 != 1 {
                continue;
            }
            for j in 0..all.len() {
                let (a, b) = (all[i], all[j]);
                if i != j && b.count > 0 && (a.kind, a.worth) == (b.kind, b.worth) && (0..3).all(|k| (a.at[k] - b.at[k]).abs() < 1.0) {
                    (all[i].count, all[i].age) = (a.count + b.count, a.age.min(b.age));
                    all[j].count = 0;
                }
            }
        }
        all.retain_mut(|o| {
            if o.count == 0 {
                return false;
            }
            (o.age, o.last) = (o.age + 1, o.at);
            let b = o.at.map(|v| v.floor() as i32);
            let soaked = crate::currents::bath(w, o.at, [0.5, 0.5], o.velocity.map(f64::from));
            (0..3).for_each(|i| o.velocity[i] += soaked.by[i] as f32);
            if w.info(b[0], b[1], b[2]).is_some_and(|i| i.lava) {
                // It hops about in lava.
                o.velocity = [self.random.triangle() * 0.2, 0.2, self.random.triangle() * 0.2];
            }
            // Its eyes are a little over its middle.
            if soaked.water > 0.425 {
                o.velocity = [o.velocity[0] * 0.99, (o.velocity[1] + 5e-4).min(0.06), o.velocity[2] * 0.99];
            } else {
                o.velocity[1] -= 0.03;
            }
            let to: [f64; 3] = std::array::from_fn(|i| middle[i] - o.at[i]);
            let far = to.iter().map(|v| v * v).sum::<f64>().sqrt();
            if alive && far < 8.0 && far > 1e-6 {
                let pull = (1.0 - far / 8.0).powi(2) * 0.1 / far;
                (0..3).for_each(|i| o.velocity[i] += (to[i] * pull) as f32);
            }
            let got = sweep(o.at, o.velocity, [0.5, 0.5], w);
            let landed = got[1] != o.velocity[1] && o.velocity[1] < 0.0;
            (0..3).for_each(|i| o.at[i] += got[i] as f64);
            let slip = if landed { 0.6 * 0.98 } else { 0.98 };
            o.velocity = [got[0] * slip, if landed { -o.velocity[1] * 0.4 } else { got[1] * 0.98 }, got[2] * slip];
            // One is taken up every other tick by whoever touches it.
            let near = (o.at[0] - me[0]).abs() < 1.55 && (o.at[2] - me[2]).abs() < 1.55 && (-1.0..2.3).contains(&(o.at[1] - me[1]));
            if alive && near && self.picked == 0 {
                self.picked = 2;
                let before = self.levels.level;
                let left = self.mend(o.worth);
                self.levels.give(left);
                let pitch = self.random.triangle() * 0.35 + 0.9;
                self.say("entity.experience_orb.pickup", me, 0.1, pitch);
                if self.levels.level / 5 > before / 5 {
                    self.say("entity.player.levelup", me, self.levels.level.min(30) as f32 / 30.0 * 0.75, 1.0);
                }
                o.count -= 1;
                if o.count == 0 {
                    return false;
                }
            }
            o.age < 6000
        });
        all.append(&mut self.orbs);
        self.orbs = all;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn levels_take_what_they_take_in_the_game() {
        // https://minecraft.wiki/w/Experience: 160 points for level 10, 550 for 20, 1395 for 30.
        for (points, level) in [(6, 0), (8, 1), (159, 9), (161, 10), (549, 19), (551, 20), (1394, 29), (1396, 30), (2921, 40)] {
            let mut l = Levels::default();
            (0..points).for_each(|_| l.give(1));
            assert_eq!(l.level, level, "{points}: {l:?}");
        }
    }
}
