//! `java.util.Random`'s generator, the one Minecraft's mobs draw from.
#[derive(Clone, Debug)]
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Self((seed ^ 0x5_deec_e66d) & ((1 << 48) - 1))
    }
    fn next(&mut self, bits: u32) -> i32 {
        self.0 = self.0.wrapping_mul(0x5_deec_e66d).wrapping_add(11) & ((1 << 48) - 1);
        (self.0 >> (48 - bits)) as i32
    }
    /// 0..n.
    pub fn int(&mut self, n: i32) -> i32 {
        if n <= 1 {
            return 0;
        }
        if n & (n - 1) == 0 {
            return ((n as i64 * self.next(31) as i64) >> 31) as i32;
        }
        loop {
            let v = self.next(31);
            let r = v % n;
            if v.wrapping_sub(r).wrapping_add(n - 1) >= 0 {
                return r;
            }
        }
    }
    /// 0..1.
    pub fn float(&mut self) -> f32 {
        self.next(24) as f32 / (1 << 24) as f32
    }
    pub fn double(&mut self) -> f64 {
        (((self.next(26) as i64) << 27) + self.next(27) as i64) as f64 / (1i64 << 53) as f64
    }
    /// -1..1, most often near 0.
    pub fn gaussian(&mut self) -> f64 {
        (-2.0 * (1.0 - self.double()).ln()).sqrt() * (std::f64::consts::TAU * self.double()).cos()
    }
    pub fn triangle(&mut self) -> f32 {
        self.float() - self.float()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn draws_what_java_draws() {
        // new Random(42): nextInt(10) three times.
        let mut r = Random::new(42);
        assert_eq!([r.int(10), r.int(10), r.int(10)], [0, 3, 8]);
    }
}
