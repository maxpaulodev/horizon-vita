//! The platform-independent half of the Vita client. Everything here runs and is tested on a PC.
pub mod anim;
pub mod art;
pub mod blocks;
pub mod clock;
pub mod deals;
pub mod cull;
pub mod currents;
pub mod edit;
pub mod effects;
pub mod enchant;
pub mod extra;
pub mod far;
pub mod finish;
pub mod font;
pub mod format;
pub mod math;
pub mod hand;
pub mod items;
pub mod looks;
pub mod loot;
pub mod mesh;
pub mod mobs;
pub mod models;
pub mod pack;
pub mod place;
pub mod recipes;
pub mod player;
pub mod random;
pub mod recordings;
pub mod rules;
pub mod sim;
pub mod sound;
pub mod person;
pub mod spear;
pub mod special;
pub mod specks;
pub mod wares;
pub mod window;

/// Faces in this order everywhere: down, up, north (-z), south (+z), west (-x), east (+x).
pub const DIRS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

/// The face opposite `dir`.
pub const fn opposite(dir: usize) -> usize {
    dir ^ 1
}
