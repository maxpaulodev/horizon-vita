//! Horizon for the PS Vita, first step: walk and fly through a prepared world.
mod app;
mod gl;
#[cfg_attr(target_os = "vita", path = "vita.rs")]
#[cfg_attr(not(target_os = "vita"), path = "pc.rs")]
mod platform;
mod render;
mod stream;

fn main() {
    platform::run();
}
