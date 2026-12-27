//! What `horizon-world` asks of `horizon-threads`, for a console: no allocator to tune, nothing to sample.
use std::num::NonZeroUsize;

/// The two cores beside the game's own.
pub fn available_parallelism() -> std::io::Result<NonZeroUsize> {
    Ok(NonZeroUsize::new(2).unwrap())
}
/// What a thread is at, for a profiler there is none of here.
pub mod work {
    pub fn set_chunk(_x: i32, _z: i32) {}
    pub fn set_block(_block: u16) {}
}
pub mod memory_budget {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub enum Pressure {
        Normal,
        Tight,
        Critical,
    }
    /// A console is always short of memory: caches keep a quarter of what a PC gives them.
    pub fn pressure() -> Pressure {
        Pressure::Tight
    }
    pub fn scaled_by(full: usize, least: usize, pressure: Pressure) -> usize {
        match pressure {
            Pressure::Normal => full,
            Pressure::Tight => (full / 4).max(least),
            Pressure::Critical => (full / 16).max(least),
        }
    }
}
