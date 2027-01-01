//! Horizon for the PS Vita: build in a prepared world, among mobs.
mod app;
mod bag;
mod creative;
mod far;
mod gl;
mod hud;
mod hear;
mod making;
// The preview on a PC has no screen to keep time with.
#[cfg_attr(not(target_os = "vita"), allow(dead_code))]
mod pace;
#[cfg_attr(target_os = "vita", path = "vita.rs")]
#[cfg_attr(not(target_os = "vita"), path = "pc.rs")]
mod platform;
mod recipes;
mod render;
mod store;
mod stream;
mod things;
mod windows;
mod worlds;

fn main() {
    platform::run();
}
