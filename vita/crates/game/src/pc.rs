//! The PC preview: draws the same game off screen with the system's OpenGL ES and saves pictures.
//!
//! `horizon-vita <world.hvw> <out.png>`; run it with no arguments for the rest.
//! Without a display set `EGL_PLATFORM=surfaceless`.
use crate::app::App;
use crate::gl;
use crate::render::{HEIGHT, WIDTH};
use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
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
    pub left: bool,
    pub right: bool,
    pub start: bool,
    pub select: bool,
    /// Where a finger is on the screen.
    pub touch: Option<[f32; 2]>,
}

/// Counts what the game itself holds: the console gives it 128 MB.
struct Counted;
static HELD: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);
static PIECES: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        MOST.fetch_max(HELD.fetch_add(l.size(), Relaxed) + l.size(), Relaxed);
        PIECES.fetch_add(1, Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        HELD.fetch_sub(l.size(), Relaxed);
        PIECES.fetch_sub(1, Relaxed);
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static MEMORY: Counted = Counted;

/// What the C library's heap has grown to, for this much in use: the console's is of the same kind and never shrinks.
fn grown() -> f32 {
    #[repr(C)]
    struct Info([i32; 10]);
    unsafe extern "C" {
        fn mallinfo() -> Info;
    }
    unsafe { mallinfo() }.0[0] as u32 as f32 / 1e6
}
/// Seconds each thread has worked, by name.
fn worked() -> Vec<(String, f32)> {
    let mut all = std::collections::BTreeMap::new();
    for t in std::fs::read_dir("/proc/self/task").into_iter().flatten().flatten() {
        let Ok(text) = std::fs::read_to_string(t.path().join("stat")) else { continue };
        let (Some(a), Some(b)) = (text.find('('), text.rfind(')')) else { continue };
        let v: Vec<&str> = text[b + 2..].split(' ').collect();
        let ticks = |i: usize| v.get(i).and_then(|n| n.parse::<f32>().ok()).unwrap_or(0.0);
        *all.entry(text[a + 1..b].to_string()).or_insert(0.0) += (ticks(11) + ticks(12)) / 100.0;
    }
    all.into_iter().collect()
}
/// The console's order among threads, roughly: with `CARD` set, those that give way there do so here.
fn behind(nice: i32) {
    unsafe extern "C" {
        fn setpriority(which: i32, who: u32, nice: i32) -> i32;
        fn gettid() -> i32;
    }
    if std::env::var_os("CARD").is_some() {
        unsafe { setpriority(0, gettid() as u32, nice) };
    }
}
/// A memory card's slowness, in milliseconds and by size, where `CARD` asks for it: guesses, not measurements.
/// What the next questions are answered with, the last one ever after: the preview has no keyboard of its own.
pub static ANSWERS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn ask(title: &str, first: &str, most: usize, _: bool) -> bool {
    println!("asks: {title} ({first}), {most} letters at most");
    ASKED.store(true, std::sync::atomic::Ordering::Relaxed);
    true
}
/// Goes to another world, which the next start opens.
pub fn restart() {
    println!("starts again");
    std::process::exit(0);
}
/// Something nobody can foresee.
pub fn chance() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_nanos() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}
pub fn asked() -> Option<Option<String>> {
    ASKED.swap(false, std::sync::atomic::Ordering::Relaxed).then(|| {
        let mut all = ANSWERS.lock().unwrap();
        if all.len() > 1 { Some(all.remove(0)) } else { all.first().cloned() }
    })
}
pub fn card(ms: f32, bytes: usize) {
    static TIMES: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    if let Some(times) = TIMES.get_or_init(|| std::env::var("CARD").ok().and_then(|s| s.parse().ok())) {
        std::thread::sleep(std::time::Duration::from_secs_f32((ms / 1000.0 + bytes as f32 / 10e6) * times));
    }
}
pub fn pin_worker(_: usize) {
    behind(3);
}
pub fn pin_card() {
    behind(5);
}
pub fn memory() -> usize {
    HELD.load(Relaxed) as usize
}
pub fn room() -> (usize, usize) {
    (0, 0)
}
pub fn pin_maker(_: usize) {
    behind(15);
}
pub fn pin_reader() {}
pub fn gpu() -> &'static str {
    "no console"
}
pub fn log(text: &str) {
    if std::env::var_os("WEIGH").is_some() {
        eprint!("[{:.1} MB] ", HELD.load(Relaxed) as f32 / 1e6);
    }
    eprintln!("{text}");
}
pub fn world() -> Option<String> {
    std::env::args().nth(1)
}
/// The looks prepared from the player's own game: `HORIZON_VITA_PACK`.
pub fn pack() -> Option<String> {
    std::env::var("HORIZON_VITA_PACK").ok()
}
/// Where saves go: `HORIZON_VITA_DATA`, else a folder that this run alone uses.
pub fn folder() -> String {
    std::env::var("HORIZON_VITA_DATA").unwrap_or_else(|_| std::env::temp_dir().join(format!("horizon-vita-{}", std::process::id())).display().to_string())
}
/// There is no speaker here: what would be heard can be written to a file, with `--wav`.
pub fn sound(mixer: Ears) {
    let _ = EARS.set(mixer);
}
type Ears = std::sync::Arc<std::sync::Mutex<horizon_vita_core::sound::Mixer>>;
static EARS: std::sync::OnceLock<Ears> = std::sync::OnceLock::new();
fn listen(heard: &mut Vec<i16>, seconds: f32) {
    let from = heard.len();
    heard.resize(from + (seconds * horizon_vita_core::sound::OUT as f32) as usize * 2, 0);
    if let Some(m) = EARS.get() {
        m.lock().unwrap().mix(&mut heard[from..]);
    }
}
fn write_wav(path: &str, heard: &[i16]) {
    let (rate, size) = (horizon_vita_core::sound::OUT as u32, heard.len() as u32 * 2);
    let mut out = b"RIFF".to_vec();
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    for v in [16, 2 << 16 | 1, rate, rate * 4, 16 << 16 | 4] {
        out.extend(v.to_le_bytes());
    }
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    heard.iter().for_each(|s| out.extend(s.to_le_bytes()));
    std::fs::write(path, out).unwrap();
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

/// Counts the dots nothing is drawn on, and tells and keeps the picture whenever there are more than ever.
fn holes(app: &App, most: &mut usize) {
    let mut px = vec![0u8; WIDTH as usize * HEIGHT as usize * 4];
    unsafe { gl::glReadPixels(0, 0, WIDTH, HEIGHT, gl::RGBA, gl::UNSIGNED_BYTE, px.as_mut_ptr().cast()) };
    let n = px.as_chunks::<4>().0.iter().filter(|p| p[0] > 250 && p[1] < 5 && p[2] > 250).count();
    if n > *most + *most / 4 {
        *most = n;
        println!("bare: {n} dots at {:.0?}", app.sim.player.pos);
        picture("/tmp/bare.png");
    }
}
fn picture(path: &str) {
    let (w, h) = (WIDTH as usize, HEIGHT as usize);
    let mut px = vec![0u8; w * h * 4];
    unsafe { gl::glReadPixels(0, 0, WIDTH, HEIGHT, gl::RGBA, gl::UNSIGNED_BYTE, px.as_mut_ptr().cast()) };
    let rgb: Vec<u8> = (0..h).rev().flat_map(|y| px[y * w * 4..][..w * 4].as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]])).collect();
    let mut e = png::Encoder::new(std::fs::File::create(path).unwrap(), WIDTH as u32, HEIGHT as u32);
    e.set_color(png::ColorType::Rgb);
    e.write_header().unwrap().write_image_data(&rgb).unwrap();
}

fn pad(name: &str) -> Pad {
    let mut p = Pad::default();
    for n in name.split('+') {
        match n {
            "x" => p.cross = true,
            "circle" => p.circle = true,
            "square" => p.square = true,
            "triangle" => p.triangle = true,
            "l" => p.l = true,
            "r" => p.r = true,
            "up" => p.up = true,
            "down" => p.down = true,
            "left" => p.left = true,
            "right" => p.right = true,
            "start" => p.start = true,
            "select" => p.select = true,
            "walk" => p.walk = [0.0, -1.0],
            "lookdown" => p.look = [0.0, 0.5],
            "turn" => p.look = [0.6, 0.0],
            "wait" => {}
            _ => match n.strip_prefix("tap@").and_then(|t| t.split_once('@')) {
                Some((x, y)) => p.touch = Some([x, y].map(|v| v.parse().expect("a place on the screen"))),
                None => panic!("no button called {n}"),
            },
        }
    }
    p
}

/// Who is there, by category, how many of the monsters are under the open sky, and what a tick takes.
fn census(app: &App, seconds: usize) {
    use horizon_vita_core::blocks::World;
    let sim = &app.sim;
    let mut kinds = std::collections::BTreeMap::<String, i32>::new();
    let open = |m: &&horizon_vita_core::mobs::Mob| { let e = m.eye().map(|v| v.floor() as i32); app.stream.light(e[0], e[1], e[2]).0 > 10 };
    sim.mobs.iter().for_each(|m| *kinds.entry(format!("{:?}", m.kind().class)).or_default() += 1);
    println!("{seconds} s: {} mobs, counted {:?}, {kinds:?}; {} monsters in the open; tick {:.2} ms", sim.mobs.len(), sim.count_by_category(), sim.mobs.iter().filter(|m| m.hostile()).filter(open).count(), app.ticking * 1000.0);
    if std::env::var("PEOPLE").is_ok() {
        for m in sim.mobs.iter().filter(|m| m.species.name() == "villager") {
            println!("   {} {} at {:.1} {:.1} {:.1}  bed {:?}  work {:?} trade {} {}{} going {}", sim.time, m.id, m.at[0], m.at[1], m.at[2], m.home, m.mark, m.second, if m.baby() { "young " } else { "" }, if m.is(horizon_vita_core::mobs::flag::SLEEP) { "asleep" } else { "awake" }, !m.idle_nav());
        }
        let mut sites = std::collections::BTreeMap::<String, i32>::new();
        sim.sites.all.iter().for_each(|s| *sites.entry(format!("{:?}", s.1)).or_default() += 1);
        println!("   {sites:?}");
        if seconds <= 20 {
            let c = sim.player.pos.map(|v| v.floor() as i32);
            for x in c[0] - 120..c[0] + 120 {
                for z in c[2] - 120..c[2] + 120 {
                    for y in 40..110 {
                        if let Some(s) = app.stream.block(x, y, z).and_then(|b| app.blocks.get(b).site) {
                            println!("   there: {s:?} {x} {y} {z}");
                        }
                    }
                }
            }
        }
    }
}
pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("horizon-vita <world.hvw> <out.png> [--at X Y Z] [--look YAW PITCH] [--radius N] [--time TICKS] [--survival] [--mobs [ONE]] [--young] [--hold ITEM] [--give ITEM COUNT]... [--put X Y Z STATE]... [--drop ITEM]... [--bench [FROM [SECONDS]]] [--press BUTTONS[:SECONDS],...] [--down]");
        eprintln!("  --press x,r:0.5,walk+x:1   buttons one after the other, each held a moment or as long as said");
        std::process::exit(2);
    }
    let has = |name: &str| args.iter().any(|a| a == name);
    let text = |name: &str| args.iter().position(|a| a == name).and_then(|p| args.get(p + 1));
    let after = |name: &str, i: usize| args.iter().position(|a| a == name).and_then(|p| args.get(p + i)).and_then(|v| v.parse::<f64>().ok());
    open_gl();
    let mut app = App::new().unwrap_or_else(|e| panic!("{e}"));
    app.hint = 0.0;
    if let (Some(x), Some(y), Some(z)) = (after("--at", 1), after("--at", 2), after("--at", 3)) {
        app.sim.player.pos = [x, y, z];
        app.sim.player.last = app.sim.player.pos;
        app.sim.player.flying = !has("--survival");
    }
    if let (Some(yaw), Some(pitch)) = (after("--look", 1), after("--look", 2)) {
        (app.sim.player.yaw, app.sim.player.pitch) = ((yaw as f32).to_radians(), (pitch as f32).to_radians());
    }
    if let Some(r) = after("--radius", 1) {
        app.radius = r as i32;
    }
    if has("--apart") {
        app.render.joined = false;
        app.stream.join(false);
    }
    app.afar = after("--far", 1).unwrap_or(0.0) as i32;
    if let Some(t) = after("--time", 1) {
        app.sim.time = t as u32;
    }
    // `--own` leaves the game as it was saved.
    if !has("--own") {
        app.sim.survival = has("--survival");
    }
    if has("--rain") {
        (app.sim.weather.raining, app.sim.weather.rain) = (true, 1.0);
        app.sim.weather.until = [12000, 12000];
    }
    app.sim.wild = has("--wild") || has("--own");
    // Looks at the land from so far off first, then goes there.
    if let (Some(x), Some(z)) = (after("--come", 1), after("--come", 2)) {
        let to = app.sim.player.pos;
        app.sim.player.pos = [to[0] + x, to[1], to[2] + z];
        app.sim.player.last = app.sim.player.pos;
        while !app.settled() {
            app.frame(&Pad::default(), 0.0, 0.0);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        app.sim.player.pos = to;
        app.sim.player.last = to;
        app.frame(&Pad::default(), 0.0, 0.0);
    }
    let begin = Instant::now();
    while !app.settled() {
        app.frame(&Pad::default(), 0.001, 0.0);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    // What the first look asks for comes after it.
    for _ in 0..3 {
        app.frame(&Pad::default(), 0.001, 0.0);
        while !app.settled() {
            app.frame(&Pad::default(), 0.001, 0.0);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    let begun = Instant::now();
    while !app.far_settled() {
        app.frame(&Pad::default(), 0.02, 0.0);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    if app.afar > 0 {
        eprintln!("{}; there after {:.1?}", app.far_stat(), begun.elapsed());
    }
    eprintln!("settled in {:.2?}, {:.1} MB of terrain", begin.elapsed(), app.render.weight() as f32 / 1e6);
    if let Some(item) = text("--hold") {
        let item = horizon_vita_core::items::by_name(&app.blocks, item).expect("no such item");
        app.sim.inventory.pick(item);
    }
    // Whatever is asked for more than once.
    let all = |name: &str, n: usize| -> Vec<&[String]> { (0..args.len()).filter(|&i| args[i] == name).filter_map(|i| args.get(i + 1..=i + n)).collect() };
    for (i, g) in all("--give", 2).into_iter().enumerate() {
        let item = horizon_vita_core::items::by_name(&app.blocks, &g[0]).unwrap_or_else(|| panic!("no item {}", g[0]));
        app.sim.inventory.slots[i] = horizon_vita_core::items::Stack::new(item, g[1].parse().expect("a count"));
    }
    // From behind (1) or from the front (2).
    app.camera = after("--camera", 1).unwrap_or(0.0) as u8;
    // Helmet, chestplate, leggings and boots, `-` for none, and what the other hand has.
    for w in all("--wear", 5) {
        for (i, n) in w.iter().enumerate().filter(|n| n.1 != "-") {
            let (name, more) = n.split_once('|').unwrap_or((n, ""));
            let s = horizon_vita_core::items::Stack { more: horizon_vita_core::extra::parse(&app.blocks, more), ..horizon_vita_core::items::Stack::new(horizon_vita_core::items::by_name(&app.blocks, name).unwrap_or_else(|| panic!("no item {name}")), 1) };
            *app.sim.inventory.armor.get_mut(i).unwrap_or(&mut app.sim.inventory.off) = s;
        }
    }
    // Such as speed:600:1,night_vision:600:0.
    for t in all("--feel", 1) {
        app.sim.ills = horizon_vita_core::effects::Effects::read(&t[0]);
    }
    for p in all("--put", 4) {
        let at: Vec<i32> = p[..3].iter().map(|v| v.parse().expect("a place")).collect();
        let id = app.blocks.state(&p[3]).unwrap_or_else(|| panic!("no block {}", p[3]));
        horizon_vita_core::blocks::Land::set(&mut app.stream, at[0], at[1], at[2], id);
    }
    for (i, d) in all("--drop", 1).into_iter().enumerate() {
        // In rows on the ground ahead.
        let item = horizon_vita_core::items::by_name(&app.blocks, &d[0]).unwrap_or_else(|| panic!("no item {}", d[0]));
        let f = horizon_vita_core::math::forward(app.sim.player.yaw, 0.0).map(f64::from);
        let (a, b, p) = (2.5 + (i / 7) as f64, (i % 7) as f64 * 0.7 - 2.1, app.sim.player.pos);
        app.sim.drop(horizon_vita_core::items::Stack::new(item, 1), [p[0] + f[0] * a - f[2] * b, p[1] + 0.5, p[2] + f[2] * a + f[0] * b]);
        app.sim.drops.last_mut().expect("just dropped").velocity = [0.0; 3];
    }
    if has("--mobs") {
        // One of each in a row, seen from the player.
        let f = horizon_vita_core::math::forward(app.sim.player.yaw, 0.0).map(f64::from);
        let p = app.sim.player.pos;
        let one = text("--mobs").and_then(|n| horizon_vita_core::mobs::Species::by_name(n));
        for (i, s) in horizon_vita_core::mobs::Species::ALL.into_iter().enumerate().filter(|s| one.is_none_or(|o| o == s.1)) {
            let (a, b) = if one.is_some() { (2.4, 0.0) } else { (5.0 + (i / 4) as f64 * 3.0, (i % 4) as f64 * 2.2 - 3.3) };
            let id = app.sim.birth(s, [p[0] + f[0] * a - f[2] * b, p[1] + 1.0, p[2] + f[2] * a + f[0] * b], has("--young"));
            if let Some(m) = app.sim.mobs.iter_mut().find(|m| m.id == id) {
                m.yaw = app.sim.player.yaw.to_degrees() + 150.0;
                (m.body_yaw, m.head_yaw) = (m.yaw, m.yaw);
                if let Some(t) = after("--trade", 1) {
                    m.second = t as u8;
                }
            }
        }
    }
    if let Some(file) = text("--state") {
        // A saved game, or some lines of one: whatever is to stand there.
        let lines = std::fs::read_to_string(file).expect("a file with a saved game");
        let blocks = app.blocks.clone();
        app.sim.load(&blocks, &format!("horizon-vita 1\n{lines}\nend\n")).expect("a sound game");
    }
    *ANSWERS.lock().unwrap() = all("--say", 1).into_iter().map(|t| t[0].replace("\\n", "\n")).collect();
    let step = 1.0 / 60.0;
    let (mut slowest, mut ticks) = (0.0f32, Vec::new());
    let mut heard = Vec::new();
    // As fast as it goes, or as the clock does.
    let (real, busy, mut last, record) = (has("--real"), has("--busy"), Instant::now(), has("--wav"));
    let mut frame = |app: &mut App, p: &Pad| {
        let start = Instant::now();
        let step = if real { std::mem::replace(&mut last, start).elapsed().as_secs_f32().clamp(step, 0.25) } else { step };
        app.frame(p, step, slowest);
        // Nothing is ever shown, so nothing else would make the driver let go of a frame's memory.
        unsafe { gl::glFinish() };
        slowest = start.elapsed().as_secs_f32();
        ticks.push(app.ticking * 1000.0);
        // The workers get the time they would have had.
        std::thread::sleep(if real && !busy { std::time::Duration::from_micros(16_667).saturating_sub(start.elapsed()) } else { std::time::Duration::from_millis(2) });
        if !record {
            heard.clear();
        }
        listen(&mut heard, step);
    };
    if let Some(speed) = after("--tour", 1) {
        // On and on in one direction, at the pace of one who walks, through all that a game has.
        let (all, begin) = (after("--tour", 2).unwrap_or(120.0), Instant::now());
        let from = [after("--tour", 3).unwrap_or(app.sim.player.pos[0]), app.sim.player.pos[2]];
        app.sim.player.pos = [from[0], 100.0, from[1]];
        app.sim.player.flying = true;
        // Until all is there the way has not begun.
        while begin.elapsed().as_secs() < 200 && app.stream.lacks(app.center(), app.radius).0 > 0 {
            frame(&mut app, &Pad::default());
        }
        println!("all there after {:.0} s, {:.1} MB", begin.elapsed().as_secs_f32(), HELD.load(Relaxed) as f32 / 1e6);
        MOST.store(0, Relaxed);
        let (begin, mut told, mut lacks, before) = (Instant::now(), 0, Vec::new(), worked());
        while begin.elapsed().as_secs_f64() < all {
            let t = begin.elapsed().as_secs_f64();
            app.sim.player.pos = [from[0] + t * speed, 100.0, from[1]];
            app.sim.player.yaw = -std::f32::consts::FRAC_PI_2;
            (app.sim.player.flying, app.sim.health) = (true, 20.0);
            frame(&mut app, &Pad::default());
            if t as i32 > told {
                told = t as i32;
                lacks.push(app.stream.lacks(app.center(), app.radius));
                if told % 20 == 0 {
                    println!("  {told} s: lacks {} columns, the nearest {} chunks off; {:.0} MB, heap {:.0}; {}", lacks[lacks.len() - 1].0, lacks[lacks.len() - 1].1, HELD.load(Relaxed) as f32 / 1e6, grown(), app.stream.stat());
                }
            }
        }
        let n = lacks.len().max(1) as f32;
        println!("tour at {speed} blocks a second: {:.1} columns lacking on average, at most {}; the nearest hole {:.1} chunks off on average, at least {}; at most {:.0} MB, heap {:.0}",
            lacks.iter().map(|l| l.0).sum::<usize>() as f32 / n, lacks.iter().map(|l| l.0).max().unwrap_or(0),
            lacks.iter().map(|l| l.1).sum::<i32>() as f32 / n, lacks.iter().map(|l| l.1).min().unwrap_or(0), MOST.load(Relaxed) as f32 / 1e6, grown());
        for (name, t) in worked() {
            let t = t - before.iter().find(|b| b.0 == name).map_or(0.0, |b| b.1);
            println!("  {name}: {:.0} % of a core", t / all as f32 * 100.0);
        }
        // What is still to be written is.
        app.save();
        while app.stream.saving() {
            frame(&mut app, &Pad::default());
        }
        std::process::exit(0);
    }
    if has("--bench") {
        frame(&mut app, &Pad::default());
        // First a way out into land nobody has seen, as many seconds as asked for.
        let begin = Instant::now();
        let from = app.sim.player.pos;
        let mut told = 0;
        while let Some(all) = after("--explore", 1).filter(|s| begin.elapsed().as_secs_f64() < *s) {
            let t = begin.elapsed().as_secs_f64();
            app.sim.player.pos = [from[0] + 200.0 + t * 6.0, from[1] + 20.0, from[2]];
            app.sim.player.flying = true;
            frame(&mut app, &Pad::default());
            if t as i32 / 10 > told {
                told = t as i32 / 10;
                eprintln!("out {t:.0} of {all:.0} s: {:.1} MB, heap {:.1}; {}", HELD.load(Relaxed) as f32 / 1e6, grown(), app.stream.stat());
            }
        }
        app.start_bench();
        if let Some(n) = after("--bench", 1) {
            app.bench_from(n as usize);
        }
        // All of it, or as many seconds as asked for.
        let mut since = Instant::now();
        let mut left = after("--bench", 2).map_or(i32::MAX, |s| (s * 60.0) as i32);
        while app.benching() && left > 0 {
            let turn = app.bench.as_ref().map(|b| b.turn);
            frame(&mut app, &Pad::default());
            left -= 1;
            if real && since.elapsed().as_secs() >= 5 {
                since = Instant::now();
                eprintln!("  {:.1} MB in {} pieces, at most {:.1}, heap {:.1}; {}", HELD.load(Relaxed) as f32 / 1e6, PIECES.load(Relaxed), MOST.load(Relaxed) as f32 / 1e6, grown(), app.stream.stat());
            }
            if app.bench.as_ref().map(|b| b.turn) != turn {
                eprintln!("scene over: {:.1} MB, at most {:.1}", HELD.load(Relaxed) as f32 / 1e6, MOST.swap(0, Relaxed) as f32 / 1e6);
            }
        }
    }
    app.blind = has("--blind");
    if let Some(how) = text("--echo") {
        // A block comes and goes before the player twice a second; how long until it is seen?
        let set = |app: &mut App, p: [i32; 3], name: &str| {
            let id = app.blocks.state(name).expect("a block");
            app.sim.change(&mut app.stream, p, id);
        };
        let top = |app: &App, x: i32, z: i32| (-64..319).rev().find(|&y| horizon_vita_core::blocks::World::info(&app.stream, x, y, z).is_some_and(|i| !i.boxes.is_empty())).unwrap_or(64);
        let home = app.sim.player.pos;
        let (mut n, mut last, mut was, mut blown, mut longest) = (0, None, Instant::now(), None, 0.0f32);
        app.sim.player.flying = true;
        while n < 60 * after("--for", 1).unwrap_or(20.0) as i32 {
            let begin = Instant::now();
            if how == "walk" {
                app.sim.player.pos = [home[0] + n as f64 / 60.0 * after("--speed", 1).unwrap_or(8.0), home[1] + 10.0, home[2]];
                if n % 600 == 0 {
                    println!("at {:.0}: {:.1} MB, heap {:.1}; {}", app.sim.player.pos[0], HELD.load(Relaxed) as f32 / 1e6, grown(), app.stream.stat());
                }
            }
            let [x, _, z] = app.sim.player.pos.map(|v| v.floor() as i32);
            if how == "water" && n % 600 == 60 {
                for d in [[-9, 5], [0, 12], [9, 5], [-3, -9], [8, -10]] {
                    let (x, z) = (x + d[0], z + d[1]);
                    let y = top(&app, x, z) + 5;
                    set(&mut app, [x, y, z], if n % 1200 == 60 { "water[level=0]" } else { "air" });
                }
            }
            if how == "boom" {
                if n % 360 == 60 {
                    let (x, z) = (x + 7 + n / 360 * 5, z + 6);
                    let y = top(&app, x, z);
                    app.sim.burst = after("--burst", 1).unwrap_or(16.0) as usize;
                    was = Instant::now();
                    app.sim.explode(&mut app.stream, [x as f64 + 0.5, y as f64 + 1.0, z as f64 + 0.5], 4.0);
                    println!("boom at {:.2} s, the rays took {:.1} ms", n as f32 / 60.0, was.elapsed().as_secs_f32() * 1000.0);
                    blown = Some((x >> 4, z >> 4));
                }
                if app.ticking > 0.0 && blown.is_some() {
                    longest = longest.max(app.ticking);
                }
                if let Some((x, z)) = blown.filter(|_| !app.sim.blasting()) {
                    app.stream.time(was, (0..9).map(|i| (x + i % 3 - 1, z + i / 3 - 1)));
                    println!("  all gone after {:.0} ms, the longest ticks of a frame took {:.1} ms", was.elapsed().as_secs_f32() * 1000.0, longest * 1000.0);
                    (blown, longest) = (None, 0.0);
                }
            } else if n % 30 == 0 && app.stream.timing() {
                println!("{:.1} s: not yet; {}", n as f32 / 60.0, app.stream.why(x + 2, z + 2));
            } else if n % 30 == 0 {
                let p = match last.take() {
                    Some(p) => {
                        set(&mut app, p, "air");
                        p
                    }
                    None => {
                        let p = [x + 2, top(&app, x + 2, z + 2) + 1, z + 2];
                        set(&mut app, p, "stone");
                        last = Some(p);
                        p
                    }
                };
                app.stream.time(Instant::now(), [(p[0] >> 4, p[2] >> 4)]);
            }
            app.frame(&Pad::default(), step, 0.0);
            n += 1;
            std::thread::sleep(std::time::Duration::from_secs_f32(step).saturating_sub(begin.elapsed()));
        }
        let show = |name: &str, all: &mut Vec<f32>| {
            all.sort_by(f32::total_cmp);
            let at = |p: f32| all.get(((all.len() as f32 - 1.0) * p) as usize).map_or(0.0, |t| t * 1000.0);
            println!("{how} {name}: {} times, half within {:.0} ms, nine in ten {:.0}, longest {:.0}", all.len(), at(0.5), at(0.9), at(1.0));
        };
        println!("a section takes {:.1} ms to mesh", app.stream.meshing.1 * 1000.0 / app.stream.meshing.0.max(1) as f32);
        show("own", &mut app.echoes);
        show("all", &mut app.waited);
        return;
    }
    let mut most_bare = 0;
    // `--watch`: how far one sees while playing, by the second, and what was lost to far land.
    let mut seen = Vec::new();
    let mut last = Pad::default();
    for press in text("--press").iter().flat_map(|p| p.split(',')) {
        let (name, seconds) = press.split_once(':').unwrap_or((press, "0.05"));
        let p = pad(name);
        app.render.bare = has("--holes");
        for i in 0..(seconds.parse::<f32>().expect("seconds") * 60.0).ceil() as usize {
            frame(&mut app, &p);
            if has("--watch") {
                seen.push(app.far_watch().0);
            }
            if app.render.bare {
                // At rest there is no excuse.
                if name == "wait" && i == 150 {
                    most_bare = 0;
                }
                holes(&app, &mut most_bare);
            }
            if has("--census") && i % 1200 == 1199 {
                census(&app, (i + 1) / 60);
            }
        }
        // With `--down` the picture is taken while the last buttons are.
        if has("--watch") {
        let near: Vec<String> = seen.chunks(60).map(|c| format!("{:.0}", c.iter().fold(f32::MAX, |a, b| a.min(*b)))).collect();
        let drawn_in: f32 = seen.windows(2).map(|w| (w[0] - w[1]).max(0.0)).sum();
        println!("haze by the second: {}", near.join(" "));
        println!("haze came nearer by {drawn_in:.0} blocks in all; real land lost {} times", app.far_watch().1);
    }
    if !has("--down") {
            frame(&mut app, &Pad::default());
        }
        last = p;
    }
    if !has("--down") {
        last = Pad::default();
    }
    for _ in 0..if std::mem::take(&mut app.blind) { 90 } else { 3 } {
        frame(&mut app, &last);
    }
    if let Some(path) = text("--wav") {
        write_wav(path, &heard);
    }
    ticks.retain(|t| *t > 0.0);
    ticks.sort_by(f32::total_cmp);
    if let Some(most) = ticks.last() {
        eprintln!("ticks: mean {:.3} ms, longest {most:.3} ms", ticks.iter().sum::<f32>() / ticks.len() as f32);
    }
    eprintln!("heap {:.1} MB", grown());
    eprintln!("memory: {:.1} MB, at most {:.1}", HELD.load(Relaxed) as f32 / 1e6, MOST.load(Relaxed) as f32 / 1e6);
    if let Some(s) = text("--meet") {
        // Goes to one of a kind and looks at it, from where nothing is in the way.
        let far = after("--from", 1).unwrap_or(5.0);
        let me = app.sim.player.pos;
        let near = |m: &&horizon_vita_core::mobs::Mob| (horizon_vita_core::mobs::distance2(m.at, me) * 100.0) as i64;
        if let Some(m) = app.sim.mobs.iter().filter(|m| m.species.name() == s && m.alive()).min_by_key(near).cloned() {
            let e = m.eye();
            let place = (0..64).map(|i| {
                let (a, up) = ((m.body_yaw as f64 + 35.0 + (i % 16) as f64 * 22.5).to_radians(), [0.35, 0.8, 0.0, -0.3][i / 16]);
                [e[0] - a.sin() * far, e[1] + up * far, e[2] + a.cos() * far]
            }).find(|p| horizon_vita_core::blocks::clear(&app.stream, *p, e));
            let p = place.unwrap_or(me);
            let d: [f64; 3] = std::array::from_fn(|i| e[i] - p[i]);
            let q = &mut app.sim.player;
            (q.pos, q.flying) = ([p[0], p[1] - 1.62, p[2]], true);
            q.last = q.pos;
            (q.yaw, q.pitch) = ((-d[0] as f32).atan2(d[2] as f32).rem_euclid(std::f32::consts::TAU), -(d[1] as f32).atan2(d[0].hypot(d[2]) as f32));
            app.sim.survival = false;
            for _ in 0..30 {
                app.frame(&Pad::default(), 0.0, 0.0);
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }
    if let Some(page) = after("--zoo", 1) {
        // Twelve kinds at a time against the sky, all as large as each other and still.
        use horizon_vita_core::mobs::{self, Mob, Species};
        let sim = &mut app.sim;
        sim.mobs.clear();
        let look = after("--look-of", 1);
        let place = mobs::Place { biome: text("--biome").map_or("plains", |v| v) };
        // Or twelve of one kind, each more badly hurt than the last.
        let kind = text("--kind").and_then(|n| Species::by_name(n));
        for (i, s) in Species::ALL.into_iter().skip(page as usize * 12).take(12).enumerate() {
            let s = kind.unwrap_or(s);
            let mut m = Mob::new(900 + i as u32, s, [0.0; 3], 0.0, 7 + page as u64);
            mobs::finish(&mut m, &place, None);
            m.growth = if has("--young") { -9000 } else { 0 };
            if let Some(l) = look {
                (m.look, m.second, m.color) = (l as u8, l as u8, l as u8);
            }
            m.flags |= after("--flags", 1).unwrap_or(0.0) as u64;
            if let Some(n) = text("--carries") {
                (m.held, m.carries) = (None, app.blocks.state(n).unwrap_or(0));
            }
            m.age = 45;
            if kind.is_some() {
                m.health = m.most * (1.0 - i as f32 / 12.0);
            }
            let (yaw, pitch) = (sim.player.yaw + (i as f32 % 4.0 - 1.5) * 0.44, sim.player.pitch + ((i / 4) as f32 - 1.12) * 0.36);
            let far = (m.height().max(m.width() * 1.5) * 3.0 + 0.6) as f64;
            let f = horizon_vita_core::math::forward(yaw, pitch).map(f64::from);
            let eye = sim.player.eye(1.0);
            m.at = std::array::from_fn(|k| eye[k] + f[k] * far - if k == 1 { m.height() as f64 / 2.0 } else { 0.0 });
            m.yaw = yaw.to_degrees() + after("--turn", 1).unwrap_or(150.0) as f32;
            (m.body_yaw, m.head_yaw) = (m.yaw, m.yaw);
            m.settle();
            sim.mobs.push(m);
        }
    }
    let stats = app.frame(&last, if has("--zoo") || has("--meet") { 0.0 } else { step }, 0.0);
    picture(&args[2]);
    let p = &app.sim.player;
    if has("--come") {
        eprintln!("sections near by with only the far view's faces: {}", app.render.coarse(p.pos));
    }
    eprintln!("{stats:?} at {:?} health {} mobs {} drops {} hit {:?}", p.pos, app.sim.health, app.sim.mobs.len(), app.sim.drops.len(), app.sim.hit.map(|h| h.at));
    app.save();
    while app.stream.saving() {
        app.frame(&Pad::default(), 0.0, 0.0);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
