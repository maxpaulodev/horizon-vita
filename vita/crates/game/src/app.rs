//! The game: input, ticks, the camera, the benchmark and the overlay. The same on the console and in the PC preview.
use crate::platform::{self, Pad};
use crate::render::{Renderer, Scene, Stats, WIDTH};
use crate::stream::Stream;
use horizon_vita_core::format::{self, FLUID, Header, S};
use horizon_vita_core::mesh::Models;
use horizon_vita_core::player::{Ground, Input, Player, TICK};
use std::sync::Arc;

pub const MIN_RADIUS: i32 = 2;
pub const MAX_RADIUS: i32 = 8;
const WHITE: [u8; 4] = [255, 255, 255, 255];
const YELLOW: [u8; 4] = [255, 214, 90, 255];
const SHADE: [u8; 4] = [0, 0, 0, 130];

pub struct App {
    header: Arc<Header>,
    models: Arc<Models>,
    stream: Stream,
    pub render: Renderer,
    pub player: Player,
    ready: bool,
    lag: f32,
    pub radius: i32,
    daylight: usize,
    overlay: bool,
    help: f32,
    last: Pad,
    since_jump: f32,
    meter: Meter,
    bench: Option<Bench>,
    report: Vec<String>,
}

struct World<'a>(&'a Header, &'a Models, &'a Stream);
impl World<'_> {
    /// `None` where nothing is loaded.
    fn state(&self, x: i32, y: i32, z: i32) -> Option<u16> {
        let c = self.2.column(x >> 4, z >> 4)?;
        let y = y - self.0.min_section * 16;
        if y < 0 {
            return None;
        }
        Some(match c.sections.get(y as usize / S) {
            Some(Some(s)) => s.blocks[format::index((x & 15) as usize, y as usize % S, (z & 15) as usize)],
            _ => 0,
        })
    }
}
impl Ground for World<'_> {
    fn boxes(&self, x: i32, y: i32, z: i32, each: &mut dyn FnMut([f32; 6])) {
        match self.state(x, y, z) {
            None => each([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]),
            Some(id) => self.1.states[id as usize].boxes.iter().for_each(|b| each(b.map(|v| v as f32 / 32.0))),
        }
    }
    fn is_liquid(&self, x: i32, y: i32, z: i32) -> bool {
        self.state(x, y, z).is_some_and(|id| self.1.states[id as usize].is(FLUID))
    }
}

/// Frame times of the last two seconds.
#[derive(Default)]
struct Meter {
    frames: std::collections::VecDeque<(f32, f32)>,
}
impl Meter {
    fn add(&mut self, frame: f32, cpu: f32) {
        self.frames.push_back((frame, cpu));
        if self.frames.len() > 120 {
            self.frames.pop_front();
        }
    }
    fn means(&self) -> (f32, f32) {
        let n = self.frames.len().max(1) as f32;
        let sum = self.frames.iter().fold((0.0, 0.0), |a, f| (a.0 + f.0, a.1 + f.1));
        (sum.0 / n, sum.1 / n)
    }
}

/// The scenes a benchmark plays, 15 seconds each, with vsync off.
const SCENES: [&str; 3] = ["TURN ON THE SPOT", "FLY OVER, NEW LAND", "LOOK DOWN FROM HIGH"];
const SCENE_TIME: f32 = 15.0;
struct Bench {
    scene: usize,
    time: f32,
    start: [f64; 3],
    frames: Vec<(f32, f32, Stats)>,
    csv: String,
    before: (Player, bool),
}

impl App {
    pub fn new() -> Result<Self, String> {
        let path = platform::world().ok_or("world.hvw not found")?;
        let header = std::fs::File::open(&path).map_err(|e| e.to_string()).and_then(|f| format::read_header(&mut std::io::BufReader::new(f)).map_err(|e| e.to_string())).map_err(|e| format!("{path}: {e}"))?;
        let render = Renderer::new(&header)?;
        let header = Arc::new(Header { atlas: Vec::new(), ..header });
        let models = Arc::new(Models::new(header.states.clone(), header.atlas_size as usize));
        let stream = Stream::new(&path, header.clone(), models.clone()).map_err(|e| e.to_string())?;
        let player = Player::new(header.spawn.map(f64::from), header.yaw);
        platform::log(&format!("world {path}: {}x{} columns, {} states", header.size_x, header.size_z, header.states.len()));
        Ok(Self { header, models, stream, render, player, ready: false, lag: 0.0, radius: 5, daylight: 0, overlay: true, help: 12.0, last: Pad::default(), since_jump: 9.0, meter: Meter::default(), bench: None, report: Vec::new() })
    }

    fn center(&self) -> (i32, i32) {
        (self.player.pos[0].floor() as i32 >> 4, self.player.pos[2].floor() as i32 >> 4)
    }
    /// Whether all terrain in range is on the GPU.
    pub fn settled(&self) -> bool {
        self.stream.settled(self.center(), self.radius) && !self.render.uploading()
    }

    /// One frame, `dt` seconds after the last; `cpu` is what the last one took to prepare.
    pub fn frame(&mut self, pad: &Pad, dt: f32, cpu: f32) -> Stats {
        let (fresh, gone) = self.stream.update(self.center(), self.radius);
        gone.into_iter().for_each(|at| self.render.forget(at));
        fresh.into_iter().for_each(|(at, m)| self.render.add(at, m));
        if !self.ready {
            return self.loading();
        }
        self.meter.add(dt, cpu);
        self.buttons(pad, dt);
        // After a stall the game goes on from where it was instead of racing to catch up.
        let step = dt.min(0.25);
        if self.bench.is_some() {
            self.play_bench(step);
        } else {
            self.look(pad, step);
            self.walk(pad, step);
        }
        let eye = self.player.eye(if self.bench.is_some() { 1.0 } else { self.lag / TICK });
        let [x, y, z] = eye.map(|v| v.floor() as i32);
        let under_water = World(&self.header, &self.models, &self.stream).is_liquid(x, y, z);
        let daylight = [1.0, 0.55, 0.12][self.daylight];
        let stats = self.render.draw(&Scene { eye, yaw: self.player.yaw, pitch: self.player.pitch, radius: self.radius, daylight, under_water });
        if let Some(b) = &mut self.bench {
            // The first second of a scene still pays for the change of place.
            if b.time > 1.0 {
                b.frames.push((dt, cpu, stats));
            }
        }
        self.draw_overlay(&stats, dt);
        stats
    }

    fn loading(&mut self) -> Stats {
        let r = self.radius;
        let total = (2 * r + 3).pow(2) as f32;
        let part = (self.stream.loaded() as f32 / total).min(1.0);
        self.render.upload();
        self.ready = self.settled();
        if self.ready {
            platform::log("start: terrain ready");
        }
        self.render.clear();
        self.render.text(330.0, 220.0, 4.0, "HORIZON VITA", WHITE);
        self.render.rect(330.0, 280.0, 300.0, 10.0, [255, 255, 255, 50]);
        self.render.rect(330.0, 280.0, 300.0 * part, 10.0, YELLOW);
        self.render.text(330.0, 300.0, 2.0, "LOADING TERRAIN", WHITE);
        self.render.overlay();
        Stats::default()
    }

    fn buttons(&mut self, pad: &Pad, dt: f32) {
        let hit = |now: bool, was: bool| now && !was;
        let was = self.last;
        self.last = *pad;
        self.since_jump += dt;
        if self.bench.is_some() {
            if hit(pad.circle, was.circle) {
                self.end_bench(false);
            }
            return;
        }
        if hit(pad.select, was.select) {
            self.overlay = !self.overlay;
        }
        if hit(pad.start, was.start) {
            self.report.clear();
            self.help = if self.help > 0.0 { 0.0 } else { 30.0 };
        }
        if hit(pad.circle, was.circle) {
            self.report.clear();
        }
        if hit(pad.triangle, was.triangle) {
            self.player.flying = !self.player.flying;
        }
        if hit(pad.square, was.square) {
            self.daylight = (self.daylight + 1) % 3;
        }
        if hit(pad.cross, was.cross) {
            if self.since_jump < 0.3 {
                self.player.flying = !self.player.flying;
                self.since_jump = 9.0;
            } else {
                self.since_jump = 0.0;
            }
        }
        if hit(pad.up, was.up) {
            self.radius = (self.radius + 1).min(MAX_RADIUS);
        }
        if hit(pad.down, was.down) {
            self.radius = (self.radius - 1).max(MIN_RADIUS);
        }
        if hit(pad.right, was.right) {
            self.start_bench();
        }
    }

    fn look(&mut self, pad: &Pad, dt: f32) {
        // Squared, for fine aim near the middle of the stick.
        let turn = pad.look.map(|v| v * v.abs() * 3.6 * dt);
        self.player.yaw = (self.player.yaw + turn[0]).rem_euclid(std::f32::consts::TAU);
        self.player.pitch = (self.player.pitch + turn[1] * 0.75).clamp(-1.55, 1.55);
    }

    fn walk(&mut self, pad: &Pad, dt: f32) {
        self.lag += dt;
        let input = Input { walk: [pad.walk[0], -pad.walk[1]], jump: pad.cross, sneak: pad.l, sprint: pad.r };
        while self.lag >= TICK {
            self.lag -= TICK;
            self.player.tick(&input, &World(&self.header, &self.models, &self.stream));
        }
    }

    pub fn start_bench(&mut self) {
        self.report.clear();
        self.help = 0.0;
        self.lag = 0.0;
        let before = (self.player.clone(), self.player.flying);
        self.player = Player::new(self.header.spawn.map(f64::from), self.header.yaw);
        self.player.flying = true;
        self.bench = Some(Bench { scene: 0, time: 0.0, start: self.player.pos, frames: Vec::new(), csv: "scene,frame_ms,cpu_ms,sections,draws,quads\n".into(), before });
        platform::vsync(false);
    }

    fn play_bench(&mut self, dt: f32) {
        let Some(b) = &mut self.bench else { return };
        b.time += dt;
        let (t, tau) = (b.time, std::f64::consts::TAU);
        let p = &mut self.player;
        let start = b.start;
        match b.scene {
            0 => {
                p.pos = start;
                (p.yaw, p.pitch) = (t * tau as f32 / SCENE_TIME * 2.0, 0.05);
            }
            1 => {
                // Out and round at 10 blocks a second, so that columns load and mesh all the way.
                let angle = t as f64 * 10.0 / 72.0;
                p.pos = [start[0] + 72.0 * angle.sin(), start[1] + 14.0, start[2] + 72.0 * (1.0 - angle.cos())];
                (p.yaw, p.pitch) = ((angle as f32 - std::f32::consts::FRAC_PI_2).rem_euclid(tau as f32), 0.2);
            }
            _ => {
                p.pos = [start[0], start[1] + 60.0, start[2]];
                (p.yaw, p.pitch) = (t * 0.4, 0.75);
            }
        }
        p.last = p.pos;
        if b.time < SCENE_TIME {
            return;
        }
        let mut frames: Vec<f32> = b.frames.iter().map(|f| f.0 * 1000.0).collect();
        for f in &b.frames {
            b.csv += &format!("{},{:.2},{:.2},{},{},{}\n", b.scene, f.0 * 1000.0, f.1 * 1000.0, f.2.sections, f.2.draws, f.2.quads);
        }
        frames.sort_by(f32::total_cmp);
        let n = b.frames.len().max(1) as f32;
        let mean = frames.iter().sum::<f32>() / n;
        let worst = &frames[frames.len() - (frames.len() / 100).max(1).min(frames.len())..];
        let low = worst.iter().sum::<f32>() / worst.len().max(1) as f32;
        let cpu = b.frames.iter().map(|f| f.1 * 1000.0).sum::<f32>() / n;
        let quads = b.frames.iter().map(|f| f.2.quads as f32).sum::<f32>() / n;
        let draws = b.frames.iter().map(|f| f.2.draws as f32).sum::<f32>() / n;
        let line = format!("{:<20} {:>5.1} FPS  1% LOW {:>5.1}  CPU {:>4.1} MS  {:>3.0} DRAWS  {:>5.0} QUADS", SCENES[b.scene], 1000.0 / mean, 1000.0 / low, cpu, draws, quads);
        platform::log(&line);
        self.report.push(line);
        (b.scene, b.time) = (b.scene + 1, 0.0);
        b.frames.clear();
        if b.scene == SCENES.len() {
            self.end_bench(true);
        }
    }

    fn end_bench(&mut self, finished: bool) {
        let Some(b) = self.bench.take() else { return };
        self.player = b.before.0;
        self.player.flying = b.before.1;
        platform::vsync(true);
        if !finished {
            self.report.clear();
            return;
        }
        let name = format!("bench-r{}.csv", self.radius);
        let saved = match platform::save(&name, b.csv.as_bytes()) {
            Ok(path) => format!("SAVED {path}"),
            Err(e) => format!("NOT SAVED: {e}"),
        };
        self.report.insert(0, format!("BENCHMARK, {} CHUNKS", self.radius));
        self.report.push(saved);
        self.report.push("CIRCLE CLOSES".into());
    }
    #[cfg(not(target_os = "vita"))]
    pub fn benching(&self) -> bool {
        self.bench.is_some()
    }

    fn draw_overlay(&mut self, s: &Stats, dt: f32) {
        let r = &mut self.render;
        if self.overlay {
            let (frame, cpu) = self.meter.means();
            let p = self.player.pos;
            r.rect(8.0, 8.0, 408.0, 68.0, SHADE);
            r.text(16.0, 14.0, 2.0, &format!("{:.0} FPS  {:.1} MS  CPU {:.1}", 1.0 / frame.max(1e-4), frame * 1000.0, cpu * 1000.0), YELLOW);
            r.text(16.0, 34.0, 2.0, &format!("{} CHUNKS  {} DRAWS  {} TRI", self.radius, s.draws, s.quads * 2), WHITE);
            r.text(16.0, 54.0, 2.0, &format!("{:.0} {:.0} {:.0}{}", p[0].floor(), p[1].floor(), p[2].floor(), if self.player.flying { "  FLYING" } else { "" }), WHITE);
        }
        if let Some(b) = &self.bench {
            r.text(16.0, 510.0, 2.0, &format!("BENCHMARK {}/{}: {}  CIRCLE STOPS", b.scene + 1, SCENES.len(), SCENES[b.scene]), YELLOW);
        }
        if !self.report.is_empty() && self.bench.is_none() {
            let h = self.report.len() as f32 * 26.0 + 24.0;
            r.rect(20.0, 180.0, WIDTH as f32 - 40.0, h, [0, 0, 0, 190]);
            for (i, line) in self.report.iter().enumerate() {
                r.text(34.0, 194.0 + i as f32 * 26.0, 1.75, line, if i == 0 { YELLOW } else { WHITE });
            }
        }
        if self.help > 0.0 {
            self.help -= dt;
            const HELP: [&str; 8] = ["LEFT STICK   MOVE", "RIGHT STICK  LOOK", "X            JUMP, TWICE TO FLY", "L / R        DOWN OR SNEAK / SPRINT", "SQUARE       TIME OF DAY", "UP / DOWN    RENDER DISTANCE", "RIGHT        BENCHMARK", "SELECT / START  NUMBERS / HELP"];
            r.rect(8.0, 372.0, 460.0, 164.0, SHADE);
            for (i, line) in HELP.iter().enumerate() {
                r.text(18.0, 380.0 + i as f32 * 19.0, 1.75, line, WHITE);
            }
        }
        r.overlay();
    }
}
