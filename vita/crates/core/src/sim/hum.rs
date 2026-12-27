//! What is heard without anyone's doing: running water, lava, fires, and the moods of caves.
use super::*;

/// Of the 667 blocks near the player the game looks at each tick, how many are looked at here. Whatever makes a
/// sound does so that much more often.
const LOOKS: i32 = 111;
const OFTENER: i32 = 667 / LOOKS;
/// How far they are, each way.
const NEAR: i32 = 16;

impl Sim {
    pub(super) fn hum(&mut self, w: &dyn World, was_under: bool) {
        let at = self.eye();
        if self.player.under != was_under {
            self.say(if was_under { "ambient.underwater.exit" } else { "ambient.underwater.enter" }, at, 0.5, 1.0);
        }
        let [x, y, z] = at.map(|v| v.floor() as i32);
        for _ in 0..LOOKS {
            let mut off = || self.hums.int(NEAR) - self.hums.int(NEAR);
            let p = [x + off(), y + off(), z + off()];
            let Some(i) = w.block(p[0], p[1], p[2]).filter(|&b| b != 0).map(|b| w.blocks().get(b)) else { continue };
            if i.fluid && !i.lava {
                if i.amount < 8 && !i.falling && self.hums.int(64 / OFTENER) == 0 {
                    let (loud, high) = (self.hums.float() * 0.25 + 0.75, self.hums.float() + 0.5);
                    self.say("block.water.ambient", middle(p), loud, high);
                }
            } else if i.lava {
                if w.block(p[0], p[1] + 1, p[2]) == Some(0) {
                    let (loud, high) = (0.2 + self.hums.float() * 0.2, 0.9 + self.hums.float() * 0.15);
                    if self.hums.int(100 / OFTENER) == 0 {
                        self.say("block.lava.pop", middle(p), loud, high);
                    }
                    if self.hums.int(200 / OFTENER) == 0 {
                        self.say("block.lava.ambient", middle(p), loud, high);
                    }
                }
            } else if i.kind == Kind::Fire {
                if self.hums.int(24 / OFTENER) == 0 {
                    let (loud, high) = (1.0 + self.hums.float(), self.hums.float() * 0.7 + 0.3);
                    self.say("block.fire.ambient", middle(p), loud, high);
                }
            } else if i.glow > 0 && self.hums.int((10 / OFTENER).max(2)) == 0 {
                match i.kind {
                    Kind::Furnace(k) => self.say(["block.furnace.fire_crackle", "block.blastfurnace.fire_crackle", "block.smoker.smoke"][k.min(2) as usize], middle(p), 1.0, 1.0),
                    _ if i.block == "campfire" => {
                        let (loud, high) = (0.5 + self.hums.float(), self.hums.float() * 0.7 + 0.6);
                        self.say("block.campfire.crackle", middle(p), loud, high);
                    }
                    _ => {}
                }
            }
        }
        // `BiomeAmbientSoundsHandler`: the longer one is in the dark, the closer something seems.
        let mut off = || self.hums.int(17) - 8;
        let p = [x + off(), y + off(), z + off()];
        let (sky, block) = w.light(p[0], p[1], p[2]);
        self.mood -= if sky > 0 { sky as f32 / 15.0 * 0.001 } else { (block as f32 - 1.0) / 6000.0 };
        if self.mood >= 1.0 {
            let d: [f64; 3] = std::array::from_fn(|i| p[i] as f64 + 0.5 - at[i]);
            let far = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(0.1);
            self.say("ambient.cave", std::array::from_fn(|i| at[i] + d[i] / far * (far + 2.0)), 1.0, 1.0);
        }
        if self.mood >= 1.0 || self.mood < 0.0 {
            self.mood = 0.0;
        }
    }
}
