//! The platform-independent half of the Vita client. Everything here runs and is tested on a PC.
pub mod cull;
pub mod font;
pub mod format;
pub mod math;
pub mod mesh;
pub mod player;

/// Faces in this order everywhere: down, up, north (-z), south (+z), west (-x), east (+x).
pub const DIRS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// The face opposite `dir`.
pub const fn opposite(dir: usize) -> usize {
    dir ^ 1
}
