//! Walking and flying at Minecraft's speeds: 20 ticks a second, drawn between ticks.
use crate::math::Vec3;

const WIDTH: f32 = 0.6;
const HEIGHT: f32 = 1.8;
pub const EYE: f32 = 1.62;
const STEP: f32 = 0.6;
pub const TICK: f32 = 0.05;

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// Right and forward, each -1..=1.
    pub walk: [f32; 2],
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
}

/// What the player can touch.
pub trait Ground {
    /// Calls `each` with the collision boxes of a block, in blocks from its corner. Unloaded land must be solid.
    fn boxes(&self, x: i32, y: i32, z: i32, each: &mut dyn FnMut([f32; 6]));
    fn is_liquid(&self, x: i32, y: i32, z: i32) -> bool;
}

#[derive(Clone, Debug)]
pub struct Player {
    /// The middle of the feet.
    pub pos: [f64; 3],
    pub last: [f64; 3],
    pub velocity: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub flying: bool,
}

impl Player {
    pub fn new(pos: [f64; 3], yaw: f32) -> Self {
        Self { pos, last: pos, velocity: [0.0; 3], yaw, pitch: 0.0, on_ground: false, flying: false }
    }

    /// The eye, `part` of the way from the last tick to this one.
    pub fn eye(&self, part: f32) -> [f64; 3] {
        let mut e: [f64; 3] = std::array::from_fn(|i| self.last[i] + (self.pos[i] - self.last[i]) * part as f64);
        e[1] += EYE as f64;
        e
    }

    pub fn tick(&mut self, input: &Input, ground: &impl Ground) {
        self.last = self.pos;
        let at = |p: &[f64; 3], up: f64| [p[0].floor() as i32, (p[1] + up).floor() as i32, p[2].floor() as i32];
        let [x, y, z] = at(&self.pos, 0.4);
        let wet = ground.is_liquid(x, y, z);
        let v = &mut self.velocity;
        let slip = if self.on_ground && !self.flying { 0.6 * 0.91 } else { 0.91 };
        let speed = if input.sprint { 1.3 } else if input.sneak && !self.flying { 0.3 } else { 1.0 };
        let accel = if self.flying {
            0.05 * if input.sprint { 2.0 } else { 1.0 }
        } else if wet {
            0.02
        } else if self.on_ground {
            0.1 * speed
        } else {
            0.02 * speed
        };
        let [mut right, mut ahead] = input.walk.map(|a| a * 0.98);
        let length = (right * right + ahead * ahead).sqrt();
        if length > 1.0 {
            (right, ahead) = (right / length, ahead / length);
        }
        let (sin, cos) = self.yaw.sin_cos();
        v[0] += (-right * cos - ahead * sin) * accel;
        v[2] += (-right * sin + ahead * cos) * accel;
        if self.flying {
            v[1] += (input.jump as i32 - input.sneak as i32) as f32 * 0.15;
        } else if wet {
            v[1] += if input.jump { 0.04 } else { 0.0 };
        } else if input.jump && self.on_ground {
            v[1] = 0.42;
            if input.sprint {
                v[0] -= sin * 0.2;
                v[2] += cos * 0.2;
            }
        }
        self.travel(ground);
        let v = &mut self.velocity;
        if self.flying {
            v[0] *= slip;
            v[2] *= slip;
            v[1] *= 0.6;
            if self.on_ground {
                self.flying = false;
            }
        } else if wet {
            v.iter_mut().for_each(|a| *a *= 0.8);
            v[1] -= 0.02;
        } else {
            v[0] *= slip;
            v[2] *= slip;
            v[1] = (v[1] - 0.08) * 0.98;
        }
    }

    fn travel(&mut self, ground: &impl Ground) {
        let want = self.velocity;
        let got = sweep(self.pos, want, ground);
        let blocked = |g: &Vec3| g[0] != want[0] || g[2] != want[2];
        let mut best = got;
        // Steps up ledges as the game does, by trying the same move from higher up.
        if blocked(&got) && self.on_ground && !self.flying {
            let up = sweep(self.pos, [0.0, STEP, 0.0], ground)[1];
            let lifted = [self.pos[0], self.pos[1] + up as f64, self.pos[2]];
            let across = sweep(lifted, [want[0], 0.0, want[2]], ground);
            let there = [lifted[0] + across[0] as f64, lifted[1], lifted[2] + across[2] as f64];
            let down = sweep(there, [0.0, -up, 0.0], ground)[1];
            if across[0].powi(2) + across[2].powi(2) > got[0].powi(2) + got[2].powi(2) + 1e-7 {
                best = [across[0], up + down, across[2]];
            }
        }
        for i in 0..3 {
            self.pos[i] += best[i] as f64;
        }
        self.on_ground = got[1] != want[1] && want[1] < 0.0;
        for i in 0..3 {
            if got[i] != want[i] && best[i] != want[i] {
                self.velocity[i] = 0.0;
            }
        }
        if self.on_ground {
            self.velocity[1] = 0.0;
        }
    }
}

/// How far the player's box gets along `by`: down or up first, then the longer way across.
fn sweep(from: [f64; 3], by: Vec3, ground: &impl Ground) -> Vec3 {
    // Relative to the block at the feet, so that single precision is enough anywhere in the world.
    let base = from.map(|v| v.floor() as i32);
    let p: Vec3 = std::array::from_fn(|i| (from[i] - base[i] as f64) as f32);
    let h = WIDTH / 2.0;
    let mut me = [p[0] - h, p[1], p[2] - h, p[0] + h, p[1] + HEIGHT, p[2] + h];
    let lo: [i32; 3] = std::array::from_fn(|i| (me[i] + by[i].min(0.0)).floor() as i32 - 1);
    let hi: [i32; 3] = std::array::from_fn(|i| (me[i + 3] + by[i].max(0.0)).floor() as i32 + 1);
    let mut boxes: Vec<[f32; 6]> = Vec::new();
    for y in lo[1]..=hi[1] {
        for z in lo[2]..=hi[2] {
            for x in lo[0]..=hi[0] {
                let o = [x as f32, y as f32, z as f32];
                ground.boxes(x + base[0], y + base[1], z + base[2], &mut |b| boxes.push(std::array::from_fn(|i| b[i] + o[i % 3])));
            }
        }
    }
    let mut out = by;
    let order = if by[0].abs() < by[2].abs() { [1, 2, 0] } else { [1, 0, 2] };
    const E: f32 = 1e-4;
    for a in order {
        let mut d = by[a];
        for b in &boxes {
            if (0..3).filter(|&i| i != a).all(|i| me[i] < b[i + 3] - E && me[i + 3] > b[i] + E) {
                if d > 0.0 && me[a + 3] <= b[a] + E {
                    d = d.min((b[a] - me[a + 3]).max(0.0));
                } else if d < 0.0 && me[a] >= b[a + 3] - E {
                    d = d.max((b[a + 3] - me[a]).min(0.0));
                }
            }
        }
        me[a] += d;
        me[a + 3] += d;
        out[a] = d;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Flat ground to y 64, a half block at x 3, a wall two high at x 8.
    struct Flat;
    impl Ground for Flat {
        fn boxes(&self, x: i32, y: i32, _: i32, each: &mut dyn FnMut([f32; 6])) {
            if y < 64 || (x == 8 && y < 66) {
                each([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
            } else if x == 3 && y == 64 {
                each([0.0, 0.0, 0.0, 1.0, 0.5, 1.0]);
            }
        }
        fn is_liquid(&self, _: i32, _: i32, _: i32) -> bool {
            false
        }
    }
    /// Yaw that walks toward +x.
    const EAST: f32 = -std::f32::consts::FRAC_PI_2;
    #[test]
    fn falls_and_lands() {
        let mut p = Player::new([0.5, 70.0, 0.5], 0.0);
        (0..60).for_each(|_| p.tick(&Input::default(), &Flat));
        assert!(p.on_ground && (p.pos[1] - 64.0).abs() < 1e-3, "{p:?}");
    }
    #[test]
    fn walks_at_the_games_speed() {
        let mut p = Player::new([100.5, 64.0, 0.5], 0.0);
        let walk = Input { walk: [0.0, 1.0], ..Default::default() };
        (0..40).for_each(|_| p.tick(&walk, &Flat));
        let from = p.pos[2];
        (0..20).for_each(|_| p.tick(&walk, &Flat));
        assert!((p.pos[2] - from - 4.317).abs() < 0.02, "{} blocks a second", p.pos[2] - from);
    }
    #[test]
    fn steps_onto_a_slab_and_stops_at_a_wall() {
        let mut p = Player::new([1.5, 64.0, 0.5], EAST);
        let walk = Input { walk: [0.0, 1.0], ..Default::default() };
        let mut top = 0.0f64;
        for _ in 0..80 {
            p.tick(&walk, &Flat);
            top = top.max(p.pos[1]);
        }
        assert!((top - 64.5).abs() < 0.01 && (p.pos[0] - 7.7).abs() < 0.01, "{p:?} {top}");
    }
    #[test]
    fn jumps_a_block_and_a_quarter() {
        let mut p = Player::new([0.5, 64.0, 0.5], 0.0);
        (0..2).for_each(|_| p.tick(&Input::default(), &Flat));
        let mut top = 0.0f64;
        for i in 0..12 {
            p.tick(&Input { jump: i == 0, ..Default::default() }, &Flat);
            top = top.max(p.pos[1]);
        }
        assert!((top - 65.252).abs() < 0.01, "{top}");
    }
}
