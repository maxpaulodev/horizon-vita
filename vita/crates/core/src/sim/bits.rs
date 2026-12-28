//! Where particles come from: blocks that break, blows, spells, mobs.
use super::*;
use crate::blocks::Info;

/// More than this are not in the air at once.
const MOST: usize = 480;
/// Nothing further away than this throws any.
const FAR: f64 = 32.0 * 32.0;

impl Sim {
    /// Whether one more is thrown there; where fewer are wanted, one in three.
    fn thrown(&mut self, at: [f64; 3]) -> bool {
        self.dust > 0 && self.particles.len() < MOST && distance2(at, self.player.pos) < FAR && (self.dust > 1 || self.random.int(3) == 0)
    }
    fn fly(&mut self, p: Particle) {
        if self.thrown(p.at) {
            self.particles.push(p);
        }
    }
    pub(super) fn puff(&mut self, what: impl Into<Puff>, at: [f64; 3], v: Vec3) {
        if self.thrown(at) {
            let p = Particle::new(&mut self.random, what.into(), at, v);
            self.particles.push(p);
        }
    }
    /// `ServerLevel.sendParticles`.
    pub(super) fn cloud(&mut self, what: impl Into<Puff>, at: [f64; 3], spread: Vec3, speed: f32, count: i32) {
        let what = what.into();
        for _ in 0..count {
            let p = std::array::from_fn(|i| at[i] + self.random.gaussian() * spread[i] as f64);
            let v = [0; 3].map(|_| self.random.gaussian() as f32 * speed);
            self.puff(what, p, v);
        }
    }
    /// `ClientLevel.addDestroyBlockEffect`: the block comes apart into pieces a quarter of a block apart.
    pub(super) fn crumble(&mut self, blocks: &Blocks, id: u16, p: [i32; 3]) {
        let info = blocks.get(id);
        if info.fluid && !info.wet {
            return;
        }
        let whole = [info.outline];
        for b in if info.reach.is_empty() { &whole[..] } else { &info.reach[..] } {
            let size: Vec3 = std::array::from_fn(|i| (b[i + 3] - b[i]).min(1.0));
            let n = size.map(|s| ((s / 0.25).ceil() as i32).max(2));
            for k in 0..n[0] * n[1] * n[2] {
                let r: Vec3 = [k % n[0], k / n[0] % n[1], k / n[0] / n[1]].iter().zip(n).map(|(&k, n)| (k as f32 + 0.5) / n as f32).collect::<Vec<_>>().try_into().unwrap_or_default();
                let at = std::array::from_fn(|i| p[i] as f64 + (r[i] * size[i] + b[i]) as f64);
                if self.thrown(at) {
                    let c = Particle::crumb(&mut self.random, id, at, r.map(|r| r - 0.5));
                    self.particles.push(c);
                }
            }
        }
    }
    /// `ParticleEngine.crack`: digging at one of its faces.
    pub(super) fn chip(&mut self, info: &Info, id: u16, p: [i32; 3], face: usize) {
        let o = info.outline;
        let d = crate::DIRS[face];
        let at = std::array::from_fn(|i| {
            p[i] as f64
                + match d[i] {
                    0 => self.random.double() * ((o[i + 3] - o[i]) as f64 - 0.2) + 0.1 + o[i] as f64,
                    1 => o[i + 3] as f64 + 0.1,
                    _ => o[i] as f64 - 0.1,
                }
        });
        let c = Particle::crumb(&mut self.random, id, at, [0.0; 3]).small();
        self.fly(c);
    }
    /// Bits of a block, thrown up from a place.
    pub(super) fn crumbs(&mut self, id: u16, at: [f64; 3], spread: f32, count: i32) {
        for _ in 0..count {
            let p = std::array::from_fn(|i| at[i] + (self.random.triangle() * spread) as f64);
            let c = Particle::crumb(&mut self.random, id, p, [0.0; 3]);
            self.fly(c);
        }
    }
    /// Bits of an item, or of a block, by name.
    pub(super) fn scraps(&mut self, blocks: &Blocks, of: &str, at: [f64; 3], spread: f32, count: i32) {
        let Some(t) = Thing::named(of) else {
            if let Some(id) = blocks.state(of) {
                self.crumbs(id, at, spread, count);
            }
            return;
        };
        for _ in 0..count {
            let p = std::array::from_fn(|i| at[i] + (self.random.triangle() * spread) as f64);
            let v = [self.random.triangle() * 0.1, self.random.float() * 0.1 + 0.05, self.random.triangle() * 0.1];
            let c = Particle::scrap(&mut self.random, t.index() as u16, p, v);
            self.fly(c);
        }
    }
    /// What mobs do and feel (`addParticlesAroundSelf` and their like), about a place.
    pub(super) fn dust(&mut self, bit: Bit, at: [f64; 3], spread: f32, count: u8) {
        for _ in 0..count {
            let p = std::array::from_fn(|i| at[i] + ((self.random.float() * 2.0 - 1.0) * spread) as f64);
            let mut some = |by: f32| [0; 3].map(|_| self.random.gaussian() as f32 * by);
            let v = match bit {
                Bit::Portal => {
                    let r = [self.random.float(), self.random.float(), self.random.float()];
                    [(r[0] - 0.5) * 2.0, -r[1], (r[2] - 0.5) * 2.0]
                }
                Bit::Ink | Bit::GlowInk => some(0.1),
                Bit::FallingNectar | Bit::Mycelium | Bit::SonicBoom | Bit::SulfurGoo => [0.0; 3],
                _ => some(0.02),
            };
            self.puff(bit, p, v);
        }
    }
    /// `LivingEntity.makePoofParticles`: what is left of one that died.
    pub(super) fn vanish(&mut self, m: &Mob) {
        for _ in 0..20 {
            let v = [0; 3].map(|_| self.random.gaussian() as f32 * 0.02);
            let (w, h) = (m.width() as f64, m.height() as f64);
            let at = [m.at[0] + (2.0 * self.random.double() - 1.0) * w - v[0] as f64 * 10.0, m.at[1] + self.random.double() * h - v[1] as f64 * 10.0, m.at[2] + (2.0 * self.random.double() - 1.0) * w - v[2] as f64 * 10.0];
            self.puff(Bit::Poof, at, v);
        }
    }
    /// `TrackingEmitter`, all of its three ticks at once: sparks off a body that was struck hard.
    pub(super) fn sparks(&mut self, bit: Bit, at: [f64; 3], size: [f32; 2]) {
        for _ in 0..48 {
            let d = [0; 3].map(|_| self.random.float() * 2.0 - 1.0);
            if d.iter().map(|c| c * c).sum::<f32>() <= 1.0 {
                let p = [at[0] + (d[0] * size[0] / 4.0) as f64, at[1] + (size[1] * (0.5 + d[1] / 4.0)) as f64, at[2] + (d[2] * size[0] / 4.0) as f64];
                self.puff(bit, p, [d[0], d[1] + 0.2, d[2]]);
            }
        }
    }
    /// `Level.addParticle` for an explosion: a small one is a single ball of fire and dust.
    pub(super) fn flash(&mut self, at: [f64; 3], power: f32) {
        if power < 2.0 {
            self.puff(Bit::Explosion, at, [1.0, 0.0, 0.0]);
            return;
        }
        // `HugeExplosionSeedParticle`: six in each of eight ticks; here all in one, the later ones smaller.
        for i in 0..32 {
            let p = at.map(|c| c + (self.random.double() - self.random.double()) * 4.0);
            self.puff(Bit::Explosion, p, [i as f32 / 32.0, 0.0, 0.0]);
        }
    }

    /// A tick for all that are in the air.
    pub(super) fn drift(&mut self, w: &dyn World) {
        let mut all = std::mem::take(&mut self.particles);
        let mut more = Vec::new();
        all.retain_mut(|p| p.tick(w, &mut self.random, &mut more));
        self.particles = all;
        for (bit, at, v) in more {
            self.puff(bit, at, v);
        }
    }
    /// How many bits of a kind are in the air.
    pub fn flying(&self, bit: Bit) -> usize {
        self.particles.iter().filter(|p| p.kind == Speck::Bit(bit)).count()
    }
}
