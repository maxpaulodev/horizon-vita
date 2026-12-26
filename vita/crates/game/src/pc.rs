//! The PC preview: draws the same game off screen with the system's OpenGL ES and saves pictures.
//!
//! `horizon-vita <world.hvw> <out.png>`; run it with no arguments for the rest.
//! Without a display set `EGL_PLATFORM=surfaceless`.
use crate::app::App;
use crate::gl;
use crate::render::{HEIGHT, WIDTH};
use std::ffi::c_void;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default)]
#[allow(dead_code)]
pub struct Pad {
    pub walk: [f32; 2],
    pub look: [f32; 2],
    pub cross: bool,
    pub circle: bool,
    pub square: bool,
    pub triangle: bool,
    pub l: bool,
    pub r: bool,
    pub up: bool,
    pub down: bool,
    pub right: bool,
    pub start: bool,
    pub select: bool,
}

pub fn pin_worker(_: usize) {}
pub fn vsync(_: bool) {}
pub fn log(text: &str) {
    eprintln!("{text}");
}
pub fn world() -> Option<String> {
    std::env::args().nth(1)
}
pub fn save(name: &str, bytes: &[u8]) -> std::io::Result<String> {
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, bytes)?;
    Ok(path.display().to_string())
}

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetDisplay(native: *const c_void) -> *mut c_void;
    fn eglInitialize(d: *mut c_void, major: *mut i32, minor: *mut i32) -> u32;
    fn eglChooseConfig(d: *mut c_void, want: *const i32, out: *mut *mut c_void, max: i32, n: *mut i32) -> u32;
    fn eglBindAPI(api: u32) -> u32;
    fn eglCreateContext(d: *mut c_void, c: *mut c_void, share: *mut c_void, want: *const i32) -> *mut c_void;
    fn eglCreatePbufferSurface(d: *mut c_void, c: *mut c_void, want: *const i32) -> *mut c_void;
    fn eglMakeCurrent(d: *mut c_void, draw: *mut c_void, read: *mut c_void, c: *mut c_void) -> u32;
}

fn open_gl() {
    unsafe {
        let d = eglGetDisplay(std::ptr::null());
        assert_ne!(eglInitialize(d, &mut 0, &mut 0), 0, "no EGL");
        // Pbuffer, ES 2, 8-bit colour, 24-bit depth.
        let want = [0x3033, 1, 0x3040, 4, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3025, 24, 0x3038];
        let (mut config, mut n) = (std::ptr::null_mut(), 0);
        eglChooseConfig(d, want.as_ptr(), &mut config, 1, &mut n);
        assert_eq!(n, 1, "no EGL config");
        eglBindAPI(0x30a0);
        let context = eglCreateContext(d, config, std::ptr::null_mut(), [0x3098, 2, 0x3038].as_ptr());
        let surface = eglCreatePbufferSurface(d, config, [0x3057, WIDTH, 0x3056, HEIGHT, 0x3038].as_ptr());
        assert_ne!(eglMakeCurrent(d, surface, surface, context), 0, "no EGL context");
    }
}

fn picture(path: &str) {
    let (w, h) = (WIDTH as usize, HEIGHT as usize);
    let mut px = vec![0u8; w * h * 4];
    unsafe { gl::glReadPixels(0, 0, WIDTH, HEIGHT, gl::RGBA, gl::UNSIGNED_BYTE, px.as_mut_ptr().cast()) };
    let rgb: Vec<u8> = (0..h).rev().flat_map(|y| px[y * w * 4..][..w * 4].chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]])).collect();
    let mut e = png::Encoder::new(std::fs::File::create(path).unwrap(), WIDTH as u32, HEIGHT as u32);
    e.set_color(png::ColorType::Rgb);
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("horizon-vita <world.hvw> <out.png> [--at X Y Z] [--look YAW PITCH] [--radius N] [--walk SECONDS] [--night] [--clean] [--bench]");
        std::process::exit(2);
    }
    let after = |name: &str, i: usize| args.iter().position(|a| a == name).and_then(|p| args.get(p + i)).and_then(|v| v.parse::<f64>().ok());
    open_gl();
    let mut app = App::new().unwrap_or_else(|e| panic!("{e}"));
    if let (Some(x), Some(y), Some(z)) = (after("--at", 1), after("--at", 2), after("--at", 3)) {
        app.player.pos = [x, y, z];
        app.player.last = app.player.pos;
        app.player.flying = true;
    }
    if let (Some(yaw), Some(pitch)) = (after("--look", 1), after("--look", 2)) {
        (app.player.yaw, app.player.pitch) = ((yaw as f32).to_radians(), (pitch as f32).to_radians());
    }
    if let Some(r) = after("--radius", 1) {
        app.radius = r as i32;
    }
    let begin = Instant::now();
    while !app.settled() {
        app.frame(&Pad::default(), 0.001, 0.0);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    eprintln!("settled in {:.2?}", begin.elapsed());
    if args.iter().any(|a| a == "--bench") {
        app.frame(&Pad::default(), 0.016, 0.0);
        app.start_bench();
        while app.benching() {
            app.frame(&Pad::default(), 1.0 / 30.0, 0.0);
        }
    }
    if args.iter().any(|a| a == "--night") {
        for _ in 0..2 {
            app.frame(&Pad { square: true, ..Pad::default() }, 0.001, 0.0);
            app.frame(&Pad::default(), 0.001, 0.0);
        }
    }
    if args.iter().any(|a| a == "--clean") {
        app.frame(&Pad { select: true, start: true, ..Pad::default() }, 0.001, 0.0);
    }
    let walk = Pad { walk: [0.0, -1.0], ..Pad::default() };
    for _ in 0..(after("--walk", 1).unwrap_or(0.0) * 60.0) as usize {
        app.frame(&walk, 1.0 / 60.0, 0.0);
    }
    let start = Instant::now();
    app.frame(&Pad::default(), 0.016, 0.0);
    let stats = app.frame(&Pad::default(), 0.016, 0.0);
    picture(&args[2]);
    eprintln!("{stats:?} at {:?}, two frames in {:.2?}", app.player.pos, start.elapsed());
}
