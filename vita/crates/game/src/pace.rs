//! How many frames a second there are at most.

/// What one may choose. Nought is as many as there can be, without a thought for the screen, which shows sixty.
pub const RATES: [u8; 7] = [20, 30, 40, 45, 50, 60, 0];

/// When the next frame is due, in whatever its time is counted.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pace(u64);
impl Pace {
    /// How long to wait at `now` for frames that are `step` apart. One that comes up to `slack` late is made up for by the
    /// next; what is later than that is let go.
    pub fn wait(&mut self, now: u64, step: u64, slack: u64) -> u64 {
        self.0 = if now > self.0 + step + slack || self.0 > now + step { now } else { self.0 + step };
        self.0.saturating_sub(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many frames that take so long begin within a second.
    fn begun(work: impl Fn(u64) -> u64, step: u64, slack: u64) -> u64 {
        let (mut p, mut now, mut n) = (Pace::default(), 5_000_000, 0);
        while now < 6_000_000 {
            now += work(n);
            now += p.wait(now, step, slack);
            n += 1;
        }
        n
    }
    #[test]
    fn frames_come_as_often_as_asked_and_a_late_one_brings_no_rush() {
        for rate in [40, 45, 50] {
            let step = 1_000_000 / rate;
            let steady = begun(|_| 9_000, step, step);
            assert!(steady.abs_diff(rate) <= 1, "{steady} of {rate}");
            // Every third takes a little too long, and the two others make up for it.
            let uneven = begun(|n| if n % 3 == 0 { step + 3_000 } else { 9_000 }, step, step);
            assert!(uneven.abs_diff(rate) <= 1, "{uneven} of {rate}");
        }
        let mut p = Pace::default();
        p.wait(1_000, 25, 25);
        // A long halt: the next is a whole step away and not at once.
        assert_eq!((p.wait(9_000, 25, 25), p.wait(9_000, 25, 25)), (0, 25));
    }
}
