//! Horizon for the PS Vita: build in a prepared world, among mobs.
mod app;
mod gl;
mod hud;
mod hear;
mod making;
#[cfg_attr(target_os = "vita", path = "vita.rs")]
#[cfg_attr(not(target_os = "vita"), path = "pc.rs")]
mod platform;
mod render;
mod store;
mod stream;
mod things;
mod windows;

fn main() {
    platform::run();
}
