//! The game around the rules: buttons, screens, the camera, what is drawn of all that moves, saving and the benchmark.
//! The same on the console and in the PC preview.
use crate::far::{self, Far};
use crate::hud::{self, YELLOW};
use crate::hear::Speaker;
use crate::making::Recipe;
use crate::pace::RATES;
use crate::platform::{self, Pad};
use crate::render::{Haze, Renderer, Scene, Stats};
use crate::store::Store;
use crate::stream::Stream;
use crate::things;
use crate::creative::{self, Bars, Creative};
use crate::recipes::Book;
use crate::windows::{Catalog, Hands};
use crate::worlds::{NAME, Page, World as Place, Worlds, seed_of};
use horizon_vita_core::art::{self, Patch, Picture};
use horizon_vita_core::blocks::{Blocks, World};
use horizon_vita_core::clock;
use horizon_vita_core::far::Looks;
use horizon_vita_core::format::{self, CELL, Header, State};
use horizon_vita_core::hand::{self, Sway};
use horizon_vita_core::items::{self, BAR, Thing};
use horizon_vita_core::math::{self, Vec3};
use horizon_vita_core::mesh::Models;
use horizon_vita_core::mobs::{Shot, Species, flag};
use horizon_vita_core::models::{self, Frame};
use horizon_vita_core::pack::{self, Pack, View, Where};
use horizon_vita_core::player::{Input, Player, TICK};
use horizon_vita_core::recipes::Recipes;
use horizon_vita_core::rules::Rules;
use horizon_vita_core::sim::{Act, Ask, Sim, Speck, Falls, Weather, What, falls};
use horizon_vita_core::sound::{Heard, Mixer, Sound};
use horizon_vita_core::spear::{self, Spear};
use horizon_vita_core::window::{self, Window};
use std::sync::{Arc, Mutex};

pub const MIN_RADIUS: i32 = 2;
pub const MAX_RADIUS: i32 = 8;
/// Minutes between two savings, for whoever wants the game to do that by itself; 0 is never.
const AUTOSAVE: [u32; 6] = [0, 1, 5, 10, 20, 30];
/// Without that, this many seconds after the last time the player is told how long ago it was, for so many seconds.
const REMIND: f32 = 600.0;
const REMINDED: f32 = 8.0;
/// Seconds the sign that the game is being saved stays, however fast that goes, and what came of it after.
const SIGN: f32 = 1.5;
/// Seconds between two looks at how much memory is in use, and from how much on it is short, until it is this little.
const WEIGH_EVERY: f32 = 5.0;
const TIGHT: usize = 215_000_000;
const ROOMY: usize = 195_000_000;
const BARS: &str = "hotbars.txt";
const SETTINGS: &str = "settings.txt";

/// What the buttons act on.
#[derive(Clone, Debug, PartialEq)]
pub enum Screen {
    Play,
    Menu(usize),
    /// How things are drawn, a page of the menu.
    Graphics(usize),
    /// Everything there is, in creative mode.
    Catalog(Catalog),
    Creative(Box<Creative>),
    /// The simulation's open window.
    Window(Hands),
    /// A book that lies open, at such a page; two of them are not seen at once.
    Book(usize),
    Help,
    /// What a benchmark found.
    Report,
    /// The worlds there are, and new ones.
    Worlds(Page),
}
impl Screen {
    /// Whether the world stands still behind it.
    fn stops(&self) -> bool {
        matches!(self, Screen::Menu(_) | Screen::Graphics(_) | Screen::Help | Screen::Report | Screen::Worlds(_))
    }
}
/// What the keyboard is open for.
#[derive(Debug, PartialEq)]
enum Asked {
    Game(Ask),
    /// The name of a world there is, and what a new one is made from.
    Name(usize),
    NewName,
    /// A word to look for among recipes or things.
    Find,
    Seed,
}
/// How far a new world has come to a place to start at.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Begin {
    Known,
    Sought,
    /// The column the game would choose; where one can stand near it is seen once the land is there.
    Found([i32; 2]),
}
/// What a new world is to be like.
#[derive(Default)]
pub struct Draft {
    pub name: String,
    pub seed: String,
    pub creative: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    Resume,
    Save,
    Autosave,
    Mode,
    /// Survival from the first day, with nothing in the bag.
    Fresh,
    Worlds,
    Distance,
    /// How far one sees land that is not there block by block.
    Afar,
    Hour,
    Clock,
    Wild,
    Bright,
    Volume,
    Music,
    Numbers,
    Camera,
    Help,
    Bench,
    Graphics,
    /// Fire, water and what else moves by itself.
    Moving,
    Particles,
    Bobbing,
    Blasts,
    Plants,
    /// Whether faces that look alike are one from afar.
    Joined,
    /// Whether things on the ground that are no blocks have depth.
    Lying,
    /// How many frames a second there are at most.
    Rate,
    /// How many animals, fish and monsters come.
    Density,
    Back,
}
pub const MENU: [Entry; 15] = [Entry::Resume, Entry::Save, Entry::Autosave, Entry::Worlds, Entry::Mode, Entry::Fresh, Entry::Graphics, Entry::Hour, Entry::Clock, Entry::Wild, Entry::Density, Entry::Volume, Entry::Music, Entry::Help, Entry::Bench];
pub const GRAPHICS: [Entry; 14] = [Entry::Distance, Entry::Afar, Entry::Rate, Entry::Camera, Entry::Bright, Entry::Moving, Entry::Particles, Entry::Plants, Entry::Joined, Entry::Lying, Entry::Bobbing, Entry::Blasts, Entry::Numbers, Entry::Back];

/// The menu's first page with the pointer on an entry.
fn menu_at(e: Entry) -> Screen {
    Screen::Menu(MENU.iter().position(|m| *m == e).unwrap_or(0))
}

pub struct App {
    pub header: Arc<Header>,
    pub models: Arc<Models>,
    pub blocks: Arc<Blocks>,
    pub stream: Stream,
    pub render: Renderer,
    pub sim: Sim,
    ready: bool,
    lag: f32,
    /// Lets time go by without a picture.
    #[cfg(not(target_os = "vita"))]
    pub blind: bool,
    pub radius: i32,
    /// How far one sees, in chunks, one of `far::DISTANCES`.
    pub afar: i32,
    far: Far,
    pub numbers: bool,
    /// The recipe book as it was left.
    pub recipes: Book,
    /// The bars that were saved in creative mode.
    pub bars: Bars,
    /// Where one looks from: 0 one's own eyes, 1 from behind, 2 from the front.
    pub camera: u8,
    sight: Sight,
    /// Since when SELECT is held.
    selecting: f32,
    /// Whether textures move, and whether steps move the view.
    pub moving: bool,
    pub bobbing: bool,
    /// How far plants are drawn, `render::PLANTS`.
    pub plants: u8,
    /// Things on the ground are flat pictures that face the player; blocks stay blocks.
    pub simple: bool,
    /// One of `pace::RATES`.
    pub limit: u8,
    /// Ticks the moving textures have gone on for.
    beat: u32,
    pub screen: Screen,
    pub hint: f32,
    /// How long the held item's name still shows.
    pub named: f32,
    /// Whether starting anew was asked for once already.
    pub sure: bool,
    /// What the game has to say, and how long that still shows.
    pub notice: Option<(std::borrow::Cow<'static, str>, f32)>,
    asking: Option<Asked>,
    pub worlds: Worlds,
    pub draft: Draft,
    begin: Begin,
    /// Why this world cannot be played.
    pub lost: Option<String>,
    /// Where the world begins.
    start: [f64; 3],
    /// On the way to another world, as soon as this one is saved.
    leaving: bool,
    going: usize,
    last: Pad,
    act: Act,
    since_jump: f32,
    since_ahead: f32,
    ahead: bool,
    sprint: bool,
    /// How long the button that throws away has been held.
    throwing: f32,
    /// How much wider than usual the view is.
    wide: f32,
    sway: Sway,
    pub volume: u8,
    /// Minecraft's brightness, in tenths.
    pub bright: u8,
    speaker: Speaker,
    /// How loud music is, 0 to 10.
    pub music: u8,
    /// Seconds played since the game was last saved, or since the start, and whether it was saved since then.
    pub since_save: f32,
    pub was_saved: bool,
    /// Minutes between two savings, 0 for only when asked.
    pub autosave: u32,
    /// Seconds since the last save began and since it was done, while there is a sign of it on the screen.
    pub sign: Option<(f32, Option<f32>)>,
    since_weighed: f32,
    /// The most that was in use, and the least the GPU had left, when that was last noted, in MB.
    noted: (usize, usize),
    /// Seconds this frame's ticks took.
    pub ticking: f32,
    /// Whether an explosion opens its hole at once.
    pub at_once: bool,
    pub meter: Meter,
    pub bench: Option<Bench>,
    /// How long changes took to be seen, all of them and those that were timed.
    pub waited: Vec<f32>,
    pub echoes: Vec<f32>,
    pub report: Vec<String>,
}

/// Frame times of the last two seconds.
#[derive(Default)]
pub struct Meter {
    frames: std::collections::VecDeque<(f32, f32)>,
}
impl Meter {
    fn add(&mut self, frame: f32, cpu: f32) {
        self.frames.push_back((frame, cpu));
        if self.frames.len() > 120 {
            self.frames.pop_front();
        }
    }
    pub fn means(&self) -> (f32, f32) {
        let n = self.frames.len().max(1) as f32;
        let sum = self.frames.iter().fold((0.0, 0.0), |a, f| (a.0 + f.0, a.1 + f.1));
        (sum.0 / n, sum.1 / n)
    }
}

/// How long SELECT is held for the numbers, seconds.
const HELD: f32 = 0.5;
/// Where one looks from and which way (`Camera`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Sight {
    pub eye: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
}
/// The scenes a benchmark plays, with vsync off. They keep their numbers, so that one version compares with another.
pub const SCENES: [&str; 12] = ["Turn on the spot", "Fly over", "Look down from high", "Forty mobs around", "Two of every kind", "Land made on the way", "Blocks put and taken", "Explosions", "Water and redstone", "Rain and particles", "All of the game", "Walk into new land"];
/// The order they come in: new land last, as it is far away, and only where it can be made.
const ORDER: [usize; 12] = [0, 1, 2, 3, 4, 6, 7, 8, 9, 10, MAKING, WALK];
const MAKING: usize = 5;
const PLACING: usize = 6;
const BLASTS: usize = 7;
const CIRCUIT: usize = 8;
const RAIN: usize = 9;
const ALL: usize = 10;
/// On from where new land was made, with all of the game: what one sees of it on the way.
const WALK: usize = 11;
/// Seconds of a scene.
fn lasts(scene: usize) -> f32 {
    match scene {
        MAKING | WALK => 60.0,
        BLASTS => 25.0,
        ALL => 30.0,
        _ => 15.0,
    }
}
const SCENE_TIME: f32 = 15.0;
/// So far out that nobody has been there.
const FAR_OUT: f64 = 200_000.0;
/// Blocks an explosion takes in a tick: a few, so that the hole opens bit by bit, or all of one explosion as the
/// original has it. Of several at once each still gets its turn.
pub const BURSTS: [usize; 2] = [16, 400];

/// A frame of a benchmark, in seconds.
struct Sample {
    whole: f32,
    /// What the one before took to prepare.
    cpu: f32,
    ticks: f32,
    /// What came in from the other cores, all that moves, and the drawing.
    land: f32,
    things: f32,
    drawing: f32,
    stats: Stats,
    /// In the second half of a scene that compares two ways.
    late: bool,
}
pub struct Bench {
    pub scene: usize,
    /// How many scenes came before it.
    pub turn: usize,
    time: f32,
    /// Ticks since it began, for scenes that go by them.
    ticks: u32,
    /// Seconds until changes were seen, in either half.
    seen: [Vec<f32>; 2],
    /// Changes that were made, and when the last explosion was, if it still takes blocks.
    asked: usize,
    blown: Option<(std::time::Instant, (i32, i32))>,
    /// A block to be taken away again, and blocks still to be set up.
    laid: Option<[i32; 3]>,
    plan: std::collections::VecDeque<([i32; 3], u16)>,
    /// What is switched on and off.
    sources: Vec<[i32; 3]>,
    /// Sections meshed before the scene, and the seconds that took.
    meshing: (usize, f32),
    /// Each second, how many columns were not to be seen yet, and how far off the nearest of them was.
    lacks: Vec<(usize, i32)>,
    /// The most that was in use at the end of a scene, in MB.
    memory: f32,
    /// Liquids of new land that began to run meanwhile: they do in the game that waits.
    runs: Vec<[i32; 3]>,
    /// What was made before the scene.
    made: (usize, usize, [f32; 3]),
    start: [f64; 3],
    frames: Vec<Sample>,
    csv: String,
    /// The game that waits meanwhile.
    before: Sim,
}

/// What light does in a frame: the day's, how much the dark is lifted, and what there is anywhere.
#[derive(Clone, Copy)]
struct Shine {
    day: f32,
    bright: f32,
    least: f32,
}
/// The colour of a light, as the terrain's shader makes it.
fn glow((sky, block): (u8, u8), s: Shine) -> Vec3 {
    let curve = |l: u8| {
        let l = l as f32 / 15.0;
        l / (4.0 - 3.0 * l)
    };
    let (day, lamp) = (curve(sky) * s.day, curve(block));
    [day + lamp, day + lamp * 0.86, 0.01 + day + lamp * 0.66].map(|v| {
        let v = (v + s.least).clamp(0.0, 1.0);
        v + (1.0 - (1.0 - v).powi(4) - v) * s.bright
    })
}

impl Bench {
    /// Whether the second of two ways is being tried.
    fn late(&self) -> bool {
        self.scene == BLASTS && self.time > lasts(BLASTS) / 2.0
    }
}

impl App {
    pub fn new() -> Result<Self, String> {
        // First of all: whatever is drawn asks whether the game's own looks are there.
        let mut notice = None;
        if let Some(path) = platform::pack() {
            match std::fs::read(&path).and_then(|b| Pack::decode(&b)) {
                Ok(p) => {
                    platform::log(&format!("looks {path}: {} items, {} flat blocks", p.items.len(), p.flat.len()));
                    pack::use_pack(p);
                }
                Err(e) => {
                    platform::log(&format!("looks {path} not used: {e}"));
                    notice = Some(("game.hvp is not of this version: copy the new one".into(), 20.0));
                }
            }
        }
        let path = platform::world().ok_or("world.hvw not found")?;
        let mut header = std::fs::File::open(&path).map_err(|e| e.to_string()).and_then(|f| format::read_header(&mut std::io::BufReader::new(f)).map_err(|e| e.to_string())).map_err(|e| format!("{path}: {e}"))?;
        let render = Renderer::new(&header)?;
        let given = Place { id: Store::given(&header), name: "First world".into(), seed: header.seed.unwrap_or(0), given: true, survival: false, start: Some(header.spawn.map(f64::from)) };
        let id = given.id.clone();
        let worlds = Worlds::new(&platform::folder(), Some(given));
        let world = worlds.now().cloned().filter(|w| !w.given);
        if let Some(w) = &world {
            // Nothing of it was made before: what the file holds is of another one.
            (header.seed, header.size_x, header.size_z) = (Some(w.seed), 0, 0);
        }
        let start = world.as_ref().map_or(Some(header.spawn.map(f64::from)), |w| w.start);
        let begin = if start.is_some() { Begin::Known } else { Begin::Sought };
        let start = start.unwrap_or([0.5, 100.0, 0.5]);
        // The states' shapes are kept once, with the models; everyone else goes by their names.
        let blocks = Arc::new(Blocks::new(&header.states));
        let optics = header.states.iter().map(|s| (s.opacity, s.glow)).collect();
        let names = header.states.iter().map(|s| State { name: s.name.clone(), ..Default::default() }).collect();
        let models = Arc::new(Models::new(header.states, header.atlas_size as usize, header.greens.clone()).moving(header.moves.iter().map(|m| m.tile)));
        let looks = Arc::new(Looks::new(&models, &header.atlas, header.atlas_size as usize / CELL, CELL));
        // The GPU has it now, and what comes next needs the room.
        header.atlas = Vec::new();
        let header = Arc::new(Header { states: names, ..header });
        let far = Far::new(header.min_section * 16);
        // Without a place to save one can still play.
        let store = Store::open(&platform::folder(), world.as_ref().map_or(&id, |w| &w.id), &header, blocks.clone()).map_err(|e| platform::log(&format!("no saving: {e}"))).ok();
        let tables = std::path::Path::new(&platform::folder()).join("land");
        let rules = match Rules::read(&tables) {
            Ok(r) if blocks.whole && r.registry.len() <= blocks.names.len() => Some(Arc::new(r)),
            Ok(_) => None,
            Err(e) => {
                platform::log(&format!("no rules of blocks: {e}"));
                None
            }
        };
        platform::log("start: rules");
        if header.seed.is_some() && rules.is_none() {
            notice = Some(("world.hvw and the folder land are of an older version: copy the new ones".into(), 30.0));
        }
        let land = header.seed.filter(|_| horizon_vita_land::fits(&header) && horizon_vita_land::tables::there(&tables)).map(|seed| Recipe { tables, seed, blocks: blocks.clone(), optics, rules: rules.clone(), sight: Some((models.clone(), looks)) });
        let stream = Stream::new(&path, header.clone(), models.clone(), blocks.clone(), store, land).map_err(|e| e.to_string())?;
        let mut sim = Sim::new(start, header.yaw);
        sim.seed = header.seed.unwrap_or(0);
        sim.rules = rules;
        if stream.saved_games().iter().any(|t| sim.load(&blocks, t).is_some()) {
            platform::log("start: saved game");
        } else {
            if world.is_some() {
                sim.random = horizon_vita_core::random::Random::new(platform::chance());
            }
            if world.as_ref().is_some_and(|w| w.survival) { sim.start_over(start) } else { sim.outfit(&blocks) }
        }
        sim.book = Recipes::new(&blocks);
        platform::log(&format!("world {path}, seed {}: {}x{} columns, {} states, {} items, {} recipes", header.seed.unwrap_or(0), header.size_x, header.size_z, header.states.len(), blocks.items.len(), sim.book.craft.len()));
        let mixer = Arc::new(Mutex::new(Mixer::default()));
        platform::sound(mixer.clone());
        let speaker = Speaker::new(mixer, &platform::folder(), sim.time as u64 ^ sim.player.pos[0].to_bits());
        let mut app = Self {
            header,
            models,
            blocks,
            stream,
            render,
            sim,
            ready: false,
            lag: 0.0,
            #[cfg(not(target_os = "vita"))]
            blind: false,
            radius: 8,
            afar: 16,
            far,
            numbers: false,
            recipes: Book::default(),
            bars: Bars::new(),
            camera: 0,
            sight: Sight::default(),
            selecting: 0.0,
            limit: 60,
            screen: Screen::Play,
            hint: 14.0,
            named: 0.0,
            sure: false,
            notice,
            asking: None,
            worlds,
            draft: Draft::default(),
            begin,
            lost: None,
            start,
            leaving: false,
            going: 0,
            last: Pad::default(),
            act: Act::default(),
            since_jump: 9.0,
            since_ahead: 9.0,
            ahead: false,
            sprint: false,
            throwing: 0.0,
            wide: 1.0,
            sway: Sway::default(),
            volume: 7,
            bright: 5,
            moving: true,
            bobbing: true,
            plants: 2,
            simple: false,
            beat: 0,
            speaker,
            music: 5,
            since_save: 0.0,
            was_saved: false,
            autosave: 10,
            sign: None,
            since_weighed: 0.0,
            noted: (0, usize::MAX),
            ticking: 0.0,
            meter: Meter::default(),
            bench: None,
            at_once: true,
            waited: Vec::new(),
            echoes: Vec::new(),
            report: Vec::new(),
        };
        // As many mobs as the game has cost a Vita too much of its time.
        app.sim.density = 50;
        app.load_settings();
        Ok(app)
    }

    /// What the menu keeps from one start to the next.
    fn load_settings(&mut self) {
        self.bars = creative::read(&self.blocks, &std::fs::read_to_string(format!("{}/{BARS}", platform::folder())).unwrap_or_default());
        let text = std::fs::read_to_string(format!("{}/{SETTINGS}", platform::folder())).unwrap_or_default();
        for (key, v) in text.lines().filter_map(|l| l.split_once(' ')).filter_map(|(k, v)| Some((k, v.parse::<i32>().ok()?))) {
            match key {
                "radius" => self.radius = v.clamp(MIN_RADIUS, MAX_RADIUS),
                "far" => self.afar = far::DISTANCES.into_iter().rfind(|d| *d <= v).unwrap_or(0),
                "joined" => self.join(v != 0),
                "volume" => self.volume = v.clamp(0, 10) as u8,
                "music" => self.music = v.clamp(0, 10) as u8,
                "bright" => self.bright = v.clamp(0, 10) as u8,
                "numbers" => self.numbers = v != 0,
                "recipes" => (self.recipes.open, self.recipes.all) = (v & 1 != 0, v & 2 != 0),
                "moving" => self.moving = v != 0,
                "bobbing" => self.bobbing = v != 0,
                "blasts" => self.at_once = v != 0,
                "autosave" => self.autosave = v as u32,
                "simple" => self.simple = v != 0,
                "limit" => self.limit = RATES.into_iter().find(|r| *r as i32 == v).unwrap_or(60),
                "density" => self.sim.density = v.clamp(25, 100) as u8,
                "plants" => self.plants = v.clamp(0, 2) as u8,
                "particles" => self.sim.dust = v.clamp(0, 2) as u8,
                _ => {}
            }
        }
    }
    fn save_settings(&self) {
        let text = format!("radius {}\nfar {}\nvolume {}\nmusic {}\nbright {}\nnumbers {}\nrecipes {}\nmoving {}\nbobbing {}\nblasts {}\nautosave {}\nplants {}\nparticles {}\nsimple {}\nlimit {}\ndensity {}\njoined {}\n", self.radius, self.afar, self.volume, self.music, self.bright, self.numbers as u8, self.recipes.open as u8 + self.recipes.all as u8 * 2, self.moving as u8, self.bobbing as u8, self.at_once as u8, self.autosave, self.plants, self.sim.dust, self.simple as u8, self.limit, self.sim.density, self.render.joined as u8);
        if let Err(e) = std::fs::write(format!("{}/{SETTINGS}", platform::folder()), text) {
            platform::log(&format!("settings not saved: {e}"));
        }
    }

    fn join(&mut self, on: bool) {
        self.render.joined = on;
        self.stream.join(on);
    }
    /// How many frames a second to show at most: a benchmark shows all it can, and while the land loads nothing waits.
    #[cfg(target_os = "vita")]
    pub fn rate(&self) -> u8 {
        match (&self.bench, self.ready) {
            (Some(_), _) => 0,
            (_, false) => 60,
            _ => self.limit,
        }
    }
    pub fn center(&self) -> (i32, i32) {
        (self.sim.player.pos[0].floor() as i32 >> 4, self.sim.player.pos[2].floor() as i32 >> 4)
    }
    /// Whether all terrain in range is on the GPU.
    pub fn settled(&self) -> bool {
        self.begin != Begin::Sought && self.stream.settled(self.center(), self.radius) && !self.render.uploading()
    }

    #[cfg(not(target_os = "vita"))]
    pub fn far_settled(&self) -> bool {
        self.far.settled()
    }
    /// How far one sees now, in blocks, and how often real land was lost to far land.
    #[cfg(not(target_os = "vita"))]
    pub fn far_watch(&self) -> (f32, usize) {
        (self.far.reach().unwrap_or(0.0), self.far.lost)
    }
    #[cfg(not(target_os = "vita"))]
    pub fn far_stat(&self) -> String {
        format!("{}, {} quads, {} made", self.far.stat(), self.render.far_weight(), self.stream.far_made().0)
    }

    /// One frame, `dt` seconds after the last; `cpu` is what the last one took to prepare.
    pub fn frame(&mut self, pad: &Pad, dt: f32, cpu: f32) -> Stats {
        if self.begin == Begin::Sought && !self.set_out(pad, dt) {
            return Stats::default();
        }
        let begin = std::time::Instant::now();
        self.stream.me = self.sim.player.pos.map(|v| v.floor() as i32);
        let news = self.stream.update(self.center(), self.radius);
        news.gone.into_iter().for_each(|at| self.render.forget(at));
        news.fresh.into_iter().for_each(|(at, m)| self.render.add(at, m));
        news.patched.into_iter().for_each(|(at, m)| self.render.patch(at, m));
        if let Some(b) = &mut self.bench {
            b.runs.extend(&news.runs);
        }
        self.sim.runs.extend(news.runs);
        self.waited.extend(news.waited);
        self.echoes.extend(news.echo);
        news.regraded.into_iter().for_each(|(at, m)| self.render.regrade(at, m));
        news.coarser.into_iter().for_each(|at| self.render.coarsen(at));
        self.far.update(self.sim.player.pos, self.radius, self.afar, &mut self.stream, &mut self.render, dt, !self.ready);
        let land = begin.elapsed().as_secs_f32();
        if !self.ready {
            return self.loading();
        }
        self.meter.add(dt, cpu);
        // After a stall the game goes on from where it was instead of racing to catch up.
        let step = dt.min(0.25);
        self.ticking = 0.0;
        self.buttons(pad, step);
        self.last = *pad;
        if self.bench.is_some() {
            self.play_bench(step);
        } else {
            self.advance(pad, step);
            // The menu stops the world: nothing is lost by staying there.
            if !self.screen.stops() {
                self.since_save += step;
                if self.autosave > 0 && self.since_save >= self.autosave as f32 * 60.0 && !self.sim.dead() && !self.stream.saving() {
                    self.save();
                }
            }
            self.ask();
            if self.leaving && !self.stream.saving() {
                self.leave();
            }
        }
        self.play_sounds(dt);
        if let Some((begun, done)) = &mut self.sign {
            *begun += dt;
            match done {
                None if *begun > SIGN && !self.stream.saving() => *done = Some(0.0),
                None => {}
                Some(t) => *t += dt,
            }
            // Bad news stays longer.
            if done.is_some_and(|t| t > if self.stream.trouble.is_some() { SIGN * 4.0 } else { SIGN }) {
                self.sign = None;
            }
        }
        // Land beyond the view is only for later: without it there is room again.
        self.since_weighed += dt;
        if self.since_weighed > WEIGH_EVERY {
            self.since_weighed = 0.0;
            let used = platform::memory();
            let (room, all) = platform::room();
            let (heap, left) = (used / 1_000_000, room / 1_000_000);
            if heap >= self.noted.0 + 10 || left + 10 <= self.noted.1 {
                self.noted = (heap.max(self.noted.0), left.min(self.noted.1));
                platform::log(&format!("memory: {heap} MB in use; the GPU has {left} of {} MB left, {} faces of far land", all / 1_000_000, self.render.far_weight()));
            }
            let tight = used > if self.stream.tight { ROOMY } else { TIGHT };
            if tight != self.stream.tight {
                platform::log(&format!("{} MB in use: {}", used / 1_000_000, if tight { "no more land beyond the view" } else { "room again" }));
                self.stream.tight = tight;
            }
        }
        #[cfg(not(target_os = "vita"))]
        if self.blind {
            self.render.tend(self.sim.player.eye(1.0).map(|v| v as f32));
            for (at, sections) in self.render.wanted.drain(..) {
                self.stream.fetch(at, sections);
            }
            return Stats::default();
        }
        let part = if self.bench.as_ref().is_some_and(|b| b.scene < 3 || b.scene == MAKING) { 1.0 } else { self.lag / TICK };
        let sight = self.look_from(part);
        self.sight = sight;
        let eye = sight.eye;
        // `AbstractClientPlayer.getFieldOfViewModifier`: running and flying widen the view.
        let p = &self.sim.player;
        let wide = if self.bench.is_some() { 1.0 } else { (1.0 + p.flying as i32 as f32 * 0.1) * (if p.sprinting { 1.3 } else { 1.0 } * p.traits.speed + 1.0) / 2.0 * if self.camera > 0 { self.sim.zoom().max(0.5) } else { self.sim.zoom() } };
        self.wide += (wide.clamp(0.1, 1.5) - self.wide) * (step * 14.0).min(1.0);
        let [x, y, z] = eye.map(|v| v.floor() as i32);
        let under_water = self.stream.info(x, y, z).is_some_and(|i| i.fluid && !i.lava);
        let noon = self.bench.as_ref().is_some_and(|b| b.scene < ALL);
        let time = if noon { 6000.0 } else { self.sim.time as f32 };
        let weather = if noon && self.bench.as_ref().is_some_and(|b| b.scene != RAIN) { Weather::default() } else { self.sim.weather };
        let daylight = if weather.flash > 0 { 1.0 } else { (clock::daylight(time) - 0.2) / 0.8 * 0.87 * weather.light() + 0.13 };
        // `LightmapRenderStateExtractor.extract`: night vision is a light that is everywhere; darkness takes some off, and comes in waves.
        let night = self.sim.sees_at_night(part);
        let gloom = self.sim.gloom.at(part);
        let wave = (((self.sim.ticks as f32 - part) * std::f32::consts::PI * 0.025).cos() * 0.45 * gloom).max(0.0);
        let shine = Shine { day: daylight, bright: (self.bright as f32 / 10.0 - gloom).max(0.0), least: (0.6 * night).max(0.04) - wave };
        let night = if gloom > 0.0 { 0.0 } else { night };
        let haze = self.haze([x, y, z], gloom);
        let still = self.bench.is_some() || self.sim.player.flying || !self.bobbing;
        let sway = if still { math::moved([0.0; 3]) } else { self.sway.view(part) };
        // `GameRenderer.renderLevel`: nausea pulls the view out of shape, and that goes round.
        let sick = self.sim.sway.at(part);
        let sway = if sick > 0.0 {
            let skew = (5.0 / (sick * sick + 5.0) - sick * 0.04).powi(2);
            let (axis, angle) = ([0.0, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2], (self.sim.reel + part * 7.0).to_radians());
            math::chain(&[math::about(axis, angle), math::sized([1.0 / skew, 1.0, 1.0]), math::about(axis, -angle), sway])
        } else {
            sway
        };
        let scene = Scene { eye, yaw: sight.yaw, pitch: sight.pitch, radius: self.radius, reach: self.far.reach(), daylight, bright: shine.bright, least: shine.least, night, haze, plants: crate::render::PLANTS[self.plants as usize], time, under_water, sway, wide: self.wide, rain: weather.rain, thunder: weather.thunder };
        self.render.look(&scene);
        let begin = std::time::Instant::now();
        self.gather(eye, part, shine);
        if weather.rain > 0.0 {
            self.shower(eye, part, shine);
        }
        let things = begin.elapsed().as_secs_f32();
        let begin = std::time::Instant::now();
        let beat = self.beat;
        self.beat = self.sim.ticks as u32;
        if self.moving && self.beat != beat {
            self.render.stir(self.beat);
        }
        let stats = self.render.draw(&scene);
        for (at, sections) in self.render.wanted.drain(..) {
            self.stream.fetch(at, sections);
        }
        if let Some(b) = &mut self.bench {
            let late = b.late();
            b.seen[late as usize].append(&mut self.echoes);
            // The first second of a scene still pays for the change of place.
            if b.time > 1.0 {
                b.frames.push(Sample { whole: dt, cpu, ticks: self.ticking, land, things, drawing: begin.elapsed().as_secs_f32(), stats, late });
            }
        }
        self.waited.clear();
        self.echoes.clear();
        self.hint = (self.hint - step).max(0.0);
        self.named = (self.named - step).max(0.0);
        self.notice = self.notice.take().map(|n| (n.0, n.1 - step)).filter(|n| n.1 > 0.0);
        hud::draw(self, &stats);
        stats
    }

    /// `Camera.alignWithEntity`: from behind and from the front it is four blocks away, or as far as there is room.
    fn look_from(&self, part: f32) -> Sight {
        let (eye, yaw, pitch) = (self.sim.player.eye(part), self.sim.view_yaw(part), self.sim.player.pitch);
        if self.camera == 0 || self.bench.is_some() {
            return Sight { eye, yaw, pitch };
        }
        let (yaw, pitch) = if self.camera == 2 { (yaw + std::f32::consts::PI, -pitch) } else { (yaw, pitch) };
        let back = math::forward(yaw, pitch).map(|v| -v as f64);
        let mut far = 4.0;
        for i in 0..8 {
            let from = std::array::from_fn(|k| eye[k] + if i >> k & 1 == 0 { -0.1 } else { 0.1 });
            far = horizon_vita_core::blocks::way_to(&self.stream, from, back, far);
        }
        Sight { eye: std::array::from_fn(|i| eye[i] + back[i] * far), yaw, pitch }
    }
    /// `FogRenderer.setupFog`: what one has the head in comes first, then what is wrong with the eyes.
    fn haze(&self, [x, y, z]: [i32; 3], gloom: f32) -> Option<Haze> {
        use horizon_vita_core::effects as fx;
        let i = self.stream.info(x, y, z)?;
        let sight = self.far.reach().unwrap_or((self.radius * 16) as f32);
        let blind = self.sim.blinded();
        if i.lava && i.fluid {
            let (near, far) = if self.sim.ills.has(fx::FIREPROOF) { (0.0, 5.0) } else { (0.25, 1.0) };
            Some(Haze { near, far, color: Some([0.6, 0.1, 0.0]), dark: 0.0 })
        } else if i.block == "powder_snow" {
            Some(Haze { near: 0.0, far: 2.0, color: Some([0.624, 0.733, 0.8]), dark: 0.0 })
        } else if blind > 0.0 {
            let far = sight + (5.0 - sight) * blind;
            Some(Haze { near: far * 0.25, far, color: None, dark: blind })
        } else if gloom > 0.0 {
            let far = sight + (15.0 - sight) * gloom;
            Some(Haze { near: far * 0.75, far, color: None, dark: gloom })
        } else {
            None
        }
    }

    fn loading(&mut self) -> Stats {
        let r = self.radius;
        let total = (2 * r + 3).pow(2) as f32;
        let part = (self.stream.loaded() as f32 / total).min(1.0);
        self.render.upload();
        self.ready = self.settled();
        if self.ready {
            platform::log("start: terrain ready");
            if let Begin::Found(at) = self.begin {
                self.arrive(at);
            }
        }
        hud::loading(&mut self.render, part, "Loading terrain");
        Stats::default()
    }

    pub fn save(&mut self) {
        (self.since_save, self.was_saved, self.sign) = (0.0, true, Some((0.0, None)));
        self.far.save(&mut self.stream);
        self.stream.save(self.sim.save(&self.blocks));
    }
    /// Minutes since the last save, now and then, for a few seconds.
    pub fn reminder(&self) -> Option<u32> {
        (self.autosave == 0 && self.since_save >= REMIND && self.since_save % REMIND < REMINDED).then_some((self.since_save / 60.0) as u32)
    }

    fn buttons(&mut self, pad: &Pad, dt: f32) {
        let was = self.last;
        // The button went down in this frame.
        let hit = |f: fn(&Pad) -> bool| f(pad) && !f(&was);
        self.since_jump += dt;
        self.since_ahead += dt;
        if self.bench.is_some() {
            if hit(|p| p.circle) {
                self.end_bench(false);
            }
            return;
        }
        // Pressed it changes the camera, held the numbers.
        if pad.select {
            let before = self.selecting;
            self.selecting += dt;
            if before < HELD && self.selecting >= HELD {
                self.numbers = !self.numbers;
            }
        } else {
            if self.selecting > 0.0 && self.selecting < HELD && self.screen == Screen::Play {
                self.camera = (self.camera + 1) % 3;
            }
            self.selecting = 0.0;
        }
        match self.screen.clone() {
            Screen::Play => self.play_buttons(pad, &was, dt),
            Screen::Menu(at) | Screen::Graphics(at) => {
                let (page, all): (fn(usize) -> Screen, &[Entry]) = if matches!(self.screen, Screen::Menu(_)) { (Screen::Menu, &MENU) } else { (Screen::Graphics, &GRAPHICS) };
                if hit(|p| p.start) {
                    self.screen = Screen::Play;
                } else if hit(|p| p.circle) {
                    self.screen = if all.len() == MENU.len() { Screen::Play } else { menu_at(Entry::Graphics) };
                } else if hit(|p| p.down) {
                    self.sure = false;
                    self.screen = page((at + 1) % all.len());
                } else if hit(|p| p.up) {
                    self.sure = false;
                    self.screen = page((at + all.len() - 1) % all.len());
                } else if hit(|p| p.cross) || hit(|p| p.right) {
                    self.choose(all[at], 1, hit(|p| p.cross));
                } else if hit(|p| p.left) {
                    self.choose(all[at], -1, false);
                }
            }
            Screen::Catalog(mut c) => {
                let open = c.buttons(pad, &was, dt, &mut self.sim, &self.blocks);
                self.named = 2.0;
                self.screen = if open { Screen::Catalog(c) } else { Screen::Play };
            }
            Screen::Creative(mut c) => {
                let open = c.buttons(pad, &was, dt, &mut self.sim, &self.blocks, &mut self.bars);
                self.named = 2.0;
                if std::mem::take(&mut c.asks) {
                    self.write(Asked::Find, "Search items", c.word(), 50, false);
                }
                if std::mem::take(&mut c.kept) && let Err(e) = std::fs::write(format!("{}/{BARS}", platform::folder()), creative::words(&self.blocks, &self.bars)) {
                    platform::log(&format!("bars not saved: {e}"));
                }
                self.screen = if open { Screen::Creative(c) } else { Screen::Play };
            }
            Screen::Window(mut hands) => {
                let open = hands.buttons(pad, &was, dt, &mut self.sim, &self.blocks);
                if (hands.book.open, hands.book.all) != (self.recipes.open, self.recipes.all) {
                    self.recipes = hands.book.clone();
                    self.save_settings();
                }
                if std::mem::take(&mut hands.asks) {
                    self.write(Asked::Find, "Search recipes", hands.book.word(), 50, false);
                }
                if !open {
                    self.recipes = hands.book.clone();
                }
                self.screen = if open { Screen::Window(hands) } else { Screen::Play };
            }
            Screen::Book(page) => {
                let Some((book, stand)) = self.sim.reading else {
                    self.screen = Screen::Play;
                    return;
                };
                let writes = book.name() == "writable_book" && stand.is_none();
                let count = book.more.get().pages.len();
                // A leaf more to write on, up to a hundred.
                let last = if writes { count.min(99) } else { count.max(1) - 1 };
                let to = if hit(|p| p.right) || hit(|p| p.r) { (page + 1).min(last) } else if hit(|p| p.left) || hit(|p| p.l) { page.saturating_sub(1) } else { page };
                if to != page {
                    let at = self.sim.eye();
                    self.sim.sounds.push(Heard { sound: Sound::Named("item.book.page_turn"), at, volume: 1.0, pitch: 1.0 });
                    self.screen = Screen::Book(to);
                    if let Some(p) = stand {
                        self.sim.leaf(&mut self.stream, p, to);
                    }
                }
                if writes && hit(|p| p.cross) {
                    let text = book.more.get().pages.get(page).cloned().unwrap_or_default();
                    self.sim.ask = Some((Ask::Page(page), text));
                }
                if writes && hit(|p| p.triangle) && count > 0 {
                    self.sim.ask = Some((Ask::Title, String::new()));
                }
                if let (Some(p), true) = (stand, hit(|p| p.square)) {
                    self.sim.take_book(&mut self.stream, p);
                    self.sim.reading = None;
                }
                if hit(|p| p.circle) || hit(|p| p.start) {
                    self.sim.reading = None;
                }
                if self.sim.reading.is_none() {
                    self.screen = Screen::Play;
                }
            }
            Screen::Worlds(page) => self.world_buttons(page, hit),
            Screen::Help | Screen::Report => {
                if hit(|p| p.start) || hit(|p| p.circle) || hit(|p| p.cross) {
                    self.screen = Screen::Play;
                }
            }
        }
        if self.screen != Screen::Play {
            self.act = Act::default();
        }
    }

    fn play_buttons(&mut self, pad: &Pad, was: &Pad, dt: f32) {
        let hit = |f: fn(&Pad) -> bool| f(pad) && !f(was);
        if self.sim.dead() {
            if hit(|p| p.cross) {
                self.sim.respawn();
                self.lag = 0.0;
            }
            return;
        }
        if hit(|p| p.start) {
            self.hint = 0.0;
            self.screen = Screen::Menu(0);
            return;
        }
        if hit(|p| p.triangle) {
            if self.sim.survival { self.open_bag() } else { self.open_all(false) }
            return;
        }
        if hit(|p| p.down) && !self.sim.survival {
            self.open_all(true);
            return;
        }
        let held = &mut self.sim.inventory.held;
        let before = *held;
        if hit(|p| p.right) {
            *held = (*held + 1) % BAR;
        }
        if hit(|p| p.left) {
            *held = (*held + BAR - 1) % BAR;
        }
        if let (Some(at), None) = (pad.touch, was.touch)
            && let Some(slot) = hud::bar_slot(at)
        {
            *held = slot;
        }
        if *held != before {
            self.named = 2.0;
        }
        if hit(|p| p.up) {
            self.sprint = !self.sprint;
        }
        if self.sim.survival {
            // Down throws one away, and all of them once it is held for half a second.
            if hit(|p| p.down) {
                self.sim.throw_held(false);
                self.throwing = 0.0;
            } else if pad.down {
                self.throwing += dt;
                if self.throwing > 0.5 {
                    self.sim.throw_held(true);
                    self.throwing = f32::MIN;
                }
            }
            if hit(|p| p.square) {
                self.sim.swap_hands();
            }
        }
        if hit(|p| p.square) && !self.sim.survival && let Some(h) = self.sim.hit {
            // Takes the block one looks at in hand.
            let id = self.stream.block(h.at[0], h.at[1], h.at[2]).unwrap_or(0);
            if let Some(item) = self.blocks.item(&self.blocks.get(id).block) {
                self.sim.inventory.pick(item);
                self.named = 2.0;
            }
        }
        if hit(|p| p.cross) {
            if self.since_jump < 0.3 && !self.sim.survival {
                self.sim.player.flying = !self.sim.player.flying;
                self.since_jump = 9.0;
            } else {
                self.since_jump = 0.0;
            }
        }
        // Twice forward, quickly, to run.
        let ahead = -pad.walk[1] > 0.7;
        if ahead && !self.ahead {
            self.sprint |= self.since_ahead < 0.35;
            self.since_ahead = 0.0;
        }
        self.ahead = if ahead { true } else { self.ahead && -pad.walk[1] > 0.3 };
        if -pad.walk[1] < 0.3 && self.since_ahead > 0.35 {
            self.sprint = false;
        }
        self.act.attack_now |= hit(|p| p.r);
        self.act.use_now |= hit(|p| p.l);
        self.act.attack = pad.r;
        self.act.use_ = pad.l;
    }

    /// All there is, for creative mode; `own` begins with what the player has.
    fn open_all(&mut self, own: bool) {
        self.screen = if pack::pack().is_some_and(|p| p.tabs.len() > 10) {
            Screen::Creative(Box::new(Creative::new(&self.blocks, &self.bars, own)))
        } else if own {
            return self.open_bag();
        } else {
            Screen::Catalog(Catalog::new(&self.blocks))
        };
    }
    fn open_bag(&mut self) {
        self.sim.window = Some(Window::new(window::Kind::Bag));
        self.screen = Screen::Window(Hands::new(&self.sim, self.recipes.clone()));
    }

    fn choose(&mut self, e: Entry, step: i32, press: bool) {
        let sure = self.sure;
        self.sure = e == Entry::Fresh && press && !sure;
        let s = &mut self.sim;
        match e {
            Entry::Resume if press => self.screen = Screen::Play,
            Entry::Save if press && !self.stream.saving() => self.save(),
            Entry::Mode => {
                s.survival = !s.survival;
                s.player.flying = false;
            }
            Entry::Fresh if press && sure => {
                s.start_over(self.start);
                self.screen = Screen::Play;
                self.lag = 0.0;
            }
            Entry::Worlds if press => self.screen = Screen::Worlds(Page::List(self.worlds.at())),
            Entry::Distance => self.radius = if press && self.radius == MAX_RADIUS { MIN_RADIUS } else { (self.radius + step).clamp(MIN_RADIUS, MAX_RADIUS) },
            Entry::Afar => {
                let at = far::DISTANCES.iter().position(|d| *d == self.afar).unwrap_or(0) as i32;
                self.afar = far::DISTANCES[(at + step).rem_euclid(far::DISTANCES.len() as i32) as usize];
            }
            Entry::Hour => s.time = (s.time as i32 + step * 1000).rem_euclid(clock::DAY as i32) as u32 / 1000 * 1000,
            Entry::Clock => s.clock_runs = !s.clock_runs,
            Entry::Wild => {
                s.wild = !s.wild;
                if !s.wild {
                    s.mobs.retain(|m| !m.hostile() || m.is(flag::KEEP));
                }
            }
            Entry::Bright => self.bright = if press && self.bright == 10 { 0 } else { (self.bright as i32 + step).clamp(0, 10) as u8 },
            Entry::Volume => self.volume = if press && self.volume == 10 { 0 } else { (self.volume as i32 + step).clamp(0, 10) as u8 },
            Entry::Music => self.music = if press && self.music == 10 { 0 } else { (self.music as i32 + step).clamp(0, 10) as u8 },
            Entry::Numbers => self.numbers = !self.numbers,
            Entry::Camera => self.camera = (self.camera as i32 + step).rem_euclid(3) as u8,
            Entry::Graphics if press => self.screen = Screen::Graphics(0),
            Entry::Back if press => self.screen = menu_at(Entry::Graphics),
            Entry::Moving => self.moving = !self.moving,
            Entry::Bobbing => self.bobbing = !self.bobbing,
            Entry::Blasts => self.at_once = !self.at_once,
            Entry::Autosave => {
                let at = AUTOSAVE.iter().position(|m| *m == self.autosave).unwrap_or(0) as i32;
                self.autosave = AUTOSAVE[(at + step).rem_euclid(AUTOSAVE.len() as i32) as usize];
            }
            Entry::Joined => self.join(!self.render.joined),
            Entry::Lying => self.simple = !self.simple,
            Entry::Rate => {
                let at = RATES.iter().position(|r| *r == self.limit).unwrap_or(0) as i32;
                self.limit = RATES[(at + step).rem_euclid(RATES.len() as i32) as usize];
            }
            Entry::Density => s.density = ((s.density as i32 / 25 - 1 + step).rem_euclid(4) * 25 + 25) as u8,
            Entry::Plants => self.plants = (self.plants as i32 + step).rem_euclid(3) as u8,
            Entry::Particles => {
                s.dust = (s.dust as i32 + step).rem_euclid(3) as u8;
                if s.dust == 0 {
                    s.particles.clear();
                }
            }
            Entry::Help if press => self.screen = Screen::Help,
            Entry::Bench if press => self.start_bench(),
            _ => {}
        }
        self.click();
        if matches!(e, Entry::Distance | Entry::Afar | Entry::Joined | Entry::Bright | Entry::Volume | Entry::Music | Entry::Numbers | Entry::Camera | Entry::Moving | Entry::Bobbing | Entry::Blasts | Entry::Autosave | Entry::Plants | Entry::Lying | Entry::Particles | Entry::Rate | Entry::Density) {
            self.save_settings();
        }
    }

    /// Looks round and runs the ticks that are due.
    fn advance(&mut self, pad: &Pad, dt: f32) {
        let playing = self.screen == Screen::Play && !self.sim.dead();
        if playing {
            // Squared, for fine aim near the middle of the stick.
            // Through a spyglass a finer touch is needed.
            let turn = pad.look.map(|v| v * v.abs() * 3.6 * dt * if self.sim.zoom() < 0.5 { 0.2 } else { 1.0 });
            let p = &mut self.sim.player;
            p.yaw = (p.yaw + turn[0]).rem_euclid(std::f32::consts::TAU);
            p.pitch = (p.pitch + turn[1] * 0.75).clamp(-1.55, 1.55);
        }
        // The menu stops the world; the bag does not.
        if self.screen.stops() {
            return;
        }
        self.lag += dt;
        self.sim.burst = BURSTS[self.at_once as usize];
        // One walks slowly while eating or with a bow drawn.
        let busy = self.sim.eating > 0 || self.sim.drawing > 0;
        let slow = if busy { 0.2 } else { 1.0 };
        let input = if playing { Input { walk: [pad.walk[0] * slow, -pad.walk[1] * slow], jump: pad.cross, sneak: pad.circle, sprint: self.sprint && !busy, hungry: false } } else { Input::default() };
        while self.lag >= TICK {
            self.lag -= TICK;
            let act = self.act;
            (self.act.attack_now, self.act.use_now) = (false, false);
            let start = std::time::Instant::now();
            self.sim.tick(&mut self.stream, &input, &act);
            let (p, held) = (&self.sim.player, self.sim.inventory.hand());
            let went = ((p.pos[0] - p.last[0]).powi(2) + (p.pos[2] - p.last[2]).powi(2)).sqrt() as f32;
            self.sway.tick(went, p.on_ground, p.pitch.to_degrees(), p.yaw.to_degrees(), if held.empty() { 0 } else { held.item });
            self.ticking += start.elapsed().as_secs_f32();
        }
        if let Some(n) = self.sim.notice.take() {
            self.notice = Some((n, 4.0));
        }
        // Somebody wants to know where the nearest of some structure stands.
        while let Some(q) = self.sim.quests.pop_front() {
            if let Some(q) = self.stream.seek(q) {
                self.sim.resolve(q, None);
            }
        }
        for (q, a) in self.stream.found() {
            self.sim.resolve(q, a);
        }
        if self.sim.reading.is_some() && self.screen == Screen::Play {
            let page = self.sim.reading.and_then(|r| r.1).and_then(|p| self.sim.fittings.get(&p)).map_or(0, |f| f.page as usize);
            self.screen = Screen::Book(page);
            self.act = Act::default();
        }
        // A block was used that has a window; or what was open is gone.
        match (&self.screen, self.sim.window.is_some()) {
            (Screen::Play, true) => {
                self.screen = Screen::Window(Hands::new(&self.sim, self.recipes.clone()));
                self.act = Act::default();
            }
            (Screen::Window(_), false) => self.screen = Screen::Play,
            _ => {}
        }
    }

    /// Has the player write what the game asks for, and hands it on.
    fn ask(&mut self) {
        if self.asking.is_some() {
            if let Some(text) = platform::asked() {
                let ask = self.asking.take();
                if let (Some(ask), Some(text)) = (ask, text) {
                    match ask {
                        Asked::Game(ask) => self.sim.written(&ask, &text),
                        Asked::Name(at) => {
                            self.worlds.rename(at, &text);
                            self.keep_worlds();
                        }
                        Asked::NewName => self.draft.name = text.trim().into(),
                        Asked::Find => match &mut self.screen {
                            Screen::Window(h) => h.book.search(&text),
                            Screen::Creative(c) => c.search(&self.blocks, &self.bars, &text),
                            _ => {}
                        },
                        Asked::Seed => self.draft.seed = text.trim().into(),
                    }
                }
            }
            return;
        }
        if let Some((ask, first)) = self.sim.ask.take() {
            let (title, most, lines) = match ask {
                Ask::Sign(..) => ("What the sign says, four lines", 96, true),
                Ask::Page(_) => ("This page", 1023, true),
                Ask::Title => ("The book's title; signed it cannot be changed", 15, false),
                Ask::Name => ("The new name", 50, false),
            };
            self.write(Asked::Game(ask), title, &first, most, lines);
        }
    }
    fn write(&mut self, what: Asked, title: &str, first: &str, most: usize, lines: bool) {
        if platform::ask(title, first, most, lines) {
            self.asking = Some(what);
        }
    }

    /// Waits for a new world to tell where one starts. Whether the land there can be made now.
    fn set_out(&mut self, pad: &Pad, dt: f32) -> bool {
        if self.lost.is_none() {
            match self.stream.begin() {
                Ok(Some([x, z])) => {
                    platform::log(&format!("start: near {x} {z}"));
                    self.begin = Begin::Found([x, z]);
                    self.sim.player.pos = [x as f64 + 0.5, 100.0, z as f64 + 0.5];
                    self.sim.player.last = self.sim.player.pos;
                    return true;
                }
                Ok(None) => {
                    hud::loading(&mut self.render, 0.0, "Making a new world");
                    return false;
                }
                Err(e) => {
                    platform::log(&format!("no such world: {e}"));
                    self.lost = Some(e);
                    self.screen = Screen::Worlds(Page::List(0));
                }
            }
        }
        // There is nothing to play here, but one can go elsewhere.
        self.buttons(pad, dt);
        self.last = *pad;
        self.ask();
        if !matches!(self.screen, Screen::Worlds(_)) {
            self.screen = Screen::Worlds(Page::List(0));
        }
        self.notice = self.notice.take().map(|n| (n.0, n.1 - dt)).filter(|n| n.1 > 0.0);
        hud::lost(self);
        false
    }
    /// Puts the player on dry ground near a place, which is where the world begins from now on.
    fn arrive(&mut self, near: [i32; 2]) {
        const FAR: i32 = 48;
        let far = |p: &[i32; 2]| (p[0] - near[0]).pow(2) + (p[1] - near[1]).pow(2);
        let mut places: Vec<[i32; 2]> = (-FAR..=FAR).flat_map(|z| (-FAR..=FAR).map(move |x| [near[0] + x, near[1] + z])).collect();
        places.sort_by_key(far);
        let top = |[x, z]: [i32; 2]| {
            let up = self.stream.top(x, z)?;
            (up - 384..up).rev().find(|y| self.stream.block(x, *y, z).is_some_and(|b| b != 0))
        };
        // On the ground if there is any near, else on whatever there is: treetops, or water.
        let ground = |at: &[i32; 2]| {
            let y = top(*at)?;
            let name = self.blocks.get(self.stream.block(at[0], y, at[1])?).block;
            matches!(name, "grass_block" | "sand" | "red_sand" | "podzol" | "mycelium" | "snow_block" | "stone" | "coarse_dirt" | "gravel" | "terracotta" | "moss_block" | "mud").then_some([at[0], y, at[1]])
        };
        let at = places.iter().find_map(ground).unwrap_or_else(|| [near[0], top(near).unwrap_or(100), near[1]]);
        let start = [at[0] as f64 + 0.5, at[1] as f64 + 1.0, at[2] as f64 + 0.5];
        self.sim.player = Player::new(start, self.sim.player.yaw);
        (self.sim.spawn, self.sim.home, self.start, self.begin) = (start, start, start, Begin::Known);
        platform::log(&format!("start: at {start:?}"));
        self.worlds.begin_at(start);
        self.keep_worlds();
    }
    fn keep_worlds(&mut self) {
        if let Err(e) = self.worlds.save() {
            platform::log(&format!("list of worlds not saved: {e}"));
            self.notice = Some(("The list of worlds could not be saved".into(), 6.0));
        }
    }

    fn world_buttons(&mut self, page: Page, hit: impl Fn(fn(&Pad) -> bool) -> bool) {
        if self.leaving || self.asking.is_some() {
            return;
        }
        let count = page.rows(self.worlds.list.len());
        let step = hit(|p| p.down) as usize + (count - 1) * hit(|p| p.up) as usize;
        let page = page.at((page.row() + step) % count);
        self.sure &= step == 0;
        self.screen = Screen::Worlds(page);
        if hit(|p| p.start) && self.lost.is_none() {
            self.screen = Screen::Play;
        } else if hit(|p| p.circle) {
            self.sure = false;
            self.screen = match page {
                Page::List(_) => menu_at(Entry::Worlds),
                Page::One(i, _) => Screen::Worlds(Page::List(i)),
                Page::New(_) => Screen::Worlds(Page::List(self.worlds.list.len())),
            };
        } else if hit(|p| p.cross) {
            self.choose_world(page);
        } else if page == Page::New(2) && (hit(|p| p.left) || hit(|p| p.right)) {
            self.draft.creative = !self.draft.creative;
        }
    }
    fn choose_world(&mut self, page: Page) {
        let sure = std::mem::take(&mut self.sure);
        let open = self.lost.is_none().then_some(self.worlds.at());
        match page {
            Page::List(i) if i < self.worlds.list.len() => self.screen = Screen::Worlds(Page::One(i, 0)),
            Page::List(_) => {
                self.draft = Draft::default();
                self.screen = Screen::Worlds(Page::New(0));
            }
            Page::One(i, 0) if Some(i) == open => self.screen = Screen::Play,
            Page::One(i, 0) => self.set_off(i),
            Page::One(i, 1) => {
                let name = self.worlds.list[i].name.clone();
                self.write(Asked::Name(i), "The world's name", &name, NAME, false);
            }
            Page::One(i, 2) if i == self.worlds.at() => self.notice = Some(("Go to another world first".into(), 4.0)),
            Page::One(_, 2) if !sure => self.sure = true,
            Page::One(i, 2) => {
                if let Err(e) = self.worlds.delete(i) {
                    platform::log(&format!("world not deleted: {e}"));
                    self.notice = Some(("The world could not be deleted".into(), 6.0));
                }
                self.screen = Screen::Worlds(Page::List(0));
            }
            Page::One(i, _) => self.screen = Screen::Worlds(Page::List(i)),
            Page::New(0) => {
                let name = self.draft.name.clone();
                self.write(Asked::NewName, "The new world's name", &name, NAME, false);
            }
            Page::New(1) => {
                let seed = self.draft.seed.clone();
                self.write(Asked::Seed, "Seed; empty leaves it to chance", &seed, 32, false);
            }
            Page::New(2) => self.draft.creative = !self.draft.creative,
            Page::New(3) if !self.stream.makes() => self.notice = Some(("New land needs world.hvw and the folder land".into(), 6.0)),
            Page::New(3) => {
                let chance = platform::chance();
                let seed = seed_of(&self.draft.seed, chance as i64);
                let at = self.worlds.add(&self.draft.name, seed, !self.draft.creative, chance.rotate_left(17));
                self.set_off(at);
            }
            Page::New(_) => self.screen = Screen::Worlds(Page::List(self.worlds.list.len())),
        }
        self.click();
    }
    /// To another world, once what was done here is saved.
    fn set_off(&mut self, to: usize) {
        self.leaving = true;
        self.going = to;
        if self.lost.is_none() {
            self.save();
        } else {
            self.leave();
        }
    }
    fn leave(&mut self) {
        self.leaving = false;
        if self.lost.is_none() && self.stream.trouble.is_some() {
            self.notice = Some(("This world could not be saved, so the game stays here".into(), 8.0));
            return;
        }
        self.worlds.go(self.going);
        if let Err(e) = self.worlds.save() {
            platform::log(&format!("list of worlds not saved: {e}"));
            self.notice = Some(("The list of worlds could not be saved".into(), 6.0));
            return;
        }
        platform::restart();
        self.notice = Some(("Close the game and start it again to get there".into(), 60.0));
    }

    /// A button of the menus.
    fn click(&mut self) {
        let at = self.sim.eye();
        self.sim.sounds.push(Heard { sound: Sound::Named("ui.button.click"), at, volume: 0.25, pitch: 1.0 });
    }
    fn play_sounds(&mut self, dt: f32) {
        let sounds = std::mem::take(&mut self.sim.sounds);
        self.speaker.tick(dt, if self.bench.is_some() { 0.0 } else { self.music as f32 / 10.0 }, self.sim.eye(), self.volume as f32 / 10.0);
        if self.volume == 0 {
            return;
        }
        let (ear, yaw) = (self.sim.eye(), self.sim.player.yaw);
        let hums = if self.bench.is_none() && !self.screen.stops() { self.sim.hums() } else { Vec::new() };
        self.speaker.hum(&hums, ear, yaw, self.volume as f32 / 10.0);
        for h in sounds {
            let off = std::array::from_fn(|i| (h.at[i] - ear[i]) as f32);
            self.speaker.play(&h, &self.blocks, off, yaw, self.volume as f32 / 10.0);
        }
    }

    /// Rain and snow around the eye, a sheet for each column of blocks: `WeatherEffectRenderer`.
    fn shower(&mut self, eye: [f64; 3], part: f32, shine: Shine) {
        const NEAR: i32 = 4;
        const HIGH: i32 = 7;
        if pack::pack().is_none() {
            return;
        }
        let (sim, w) = (&self.sim, &self.stream);
        let [ex, ey, ez] = eye.map(|v| v.floor() as i32);
        let t = sim.ticks as f32 + part;
        for z in -NEAR..=NEAR {
            for x in -NEAR..=NEAR {
                let (px, pz) = (ex + x, ez + z);
                let kind = falls(w.grass(px, pz));
                // Under a roof as high as one looks here, none falls.
                if kind == Falls::Nothing || w.light(px, ey + HIGH, pz).0 < 15 {
                    continue;
                }
                let ground = (ey - HIGH..=ey + HIGH).rev().find(|&y| w.info(px, y, pz).is_some_and(|i| i.fluid || !i.boxes.is_empty())).map_or(ey - HIGH, |y| y + 1);
                let (low, high) = (ground.max(ey - HIGH) as f32, (ey + HIGH) as f32);
                if low >= high {
                    continue;
                }
                let (dx, dz) = ((px as f64 + 0.5 - eye[0]) as f32, (pz as f64 + 0.5 - eye[2]) as f32);
                let far = (dx * dx + dz * dz).sqrt().max(0.01);
                let (ax, az) = (-dz / far * 0.5, dx / far * 0.5);
                // Each column falls at a pace of its own.
                let seed = (px.wrapping_mul(3129871) ^ pz.wrapping_mul(116129781)) as u32;
                let chance = (seed.wrapping_mul(seed).wrapping_mul(42317861).wrapping_add(seed.wrapping_mul(11)) >> 16 & 0xff) as f32 / 255.0;
                let (off, picture) = if kind == Falls::Rain { (-(t + chance * 32.0) / 32.0 * (3.0 + chance), Picture::Rain) } else { (-(t + chance * 512.0) / 512.0 * 2.0, Picture::Snow) };
                let off = off.rem_euclid(1.0);
                let l = glow(w.light(px, (ey).max(ground), pz), shine);
                let alpha = ((1.0 - (far / NEAR as f32).min(1.0).powi(2)) * 0.5 + 0.5) * sim.weather.rain * 255.0;
                let color = models::tinted(l, 1.0, alpha as u8);
                let p = art::picture(picture);
                // The picture is four blocks high and begins again where it ends.
                let v = |y: f32| off - y / 4.0;
                let (mut top, base) = (high, eye[1]);
                while top > low {
                    let turn = v(top).floor();
                    let bottom = ((off - turn - 1.0) * 4.0).max(low);
                    // Rounding may leave nothing to go on with.
                    if bottom >= top - 1e-3 {
                        top -= 1e-2;
                        continue;
                    }
                    let (a, b) = ((v(top) - turn).clamp(0.0, 1.0), (v(bottom) - turn).clamp(0.0, 1.0));
                    let (y1, y0) = ((top as f64 - base) as f32, (bottom as f64 - base) as f32);
                    let corner = |s: f32, y: f32, u: f32, v: f32| models::Vertex { pos: [dx + ax * s, y, dz + az * s], uv: p.uv(u, v), color };
                    self.render.moving.glass.extend([corner(-1.0, y1, 0.0, a), corner(-1.0, y0, 0.0, b), corner(1.0, y0, 1.0, b), corner(1.0, y1, 1.0, a)]);
                    top = bottom;
                }
            }
        }
    }
    /// Has the maps that are to be seen on the sheet: those in hand, and those in frames near by.
    fn charts(&mut self, eye: [f64; 3]) -> Vec<(u32, Patch)> {
        let sim = &self.sim;
        let mut ids: Vec<u32> = [sim.inventory.hand(), sim.inventory.off].iter().filter_map(|s| sim.map_of(s)).collect();
        for f in &sim.fixtures {
            if let What::Frame(_, s, _) = &f.what && (0..3).all(|i| (f.at[i] - eye[i]).abs() < 48.0) {
                ids.extend(sim.map_of(s));
            }
        }
        ids.dedup();
        ids.into_iter().filter_map(|id| Some((id, self.render.chart(id, sim.maps.get(&id)?)?))).collect()
    }
    /// All that is not terrain, as triangles.
    fn gather(&mut self, eye: [f64; 3], part: f32, shine: Shine) {
        let charts = self.charts(eye);
        let (mv, open) = (&mut self.render.moving, &self.render.open);
        let (w, sim, look) = (&self.stream, &self.sim, &self.models);
        let from_eye = |last: [f64; 3], at: [f64; 3]| -> Vec3 { std::array::from_fn(|i| (last[i] + (at[i] - last[i]) * part as f64 - eye[i]) as f32) };
        let light = |at: [f64; 3]| {
            // A little up: what lies on a slab, a path or a field would be in the dark of that block.
            let b = [at[0], at[1] + 0.2, at[2]].map(|v| v.floor() as i32);
            let there = w.light(b[0], b[1], b[2]);
            let l = if w.info(b[0], b[1], b[2]).is_some_and(|i| i.opaque || !i.boxes.is_empty()) { let up = w.light(b[0], b[1] + 1, b[2]); (there.0.max(up.0), there.1.max(up.1)) } else { there };
            glow(l, shine)
        };
        let (gaze, nod) = (self.sight.yaw, self.sight.pitch);
        let ahead = math::forward(gaze, nod);
        // Behind one's back, or lost in the haze.
        let shows = |at: Vec3, size: f32| {
            let far = (self.radius * 16) as f32;
            math::dot(at, ahead) > -size && at[0] * at[0] + at[2] * at[2] < far * far && open.near(std::array::from_fn(|i| eye[i] + at[i] as f64), size as f64)
        };
        for m in &sim.mobs {
            // `Entity.shouldRenderAtSqrDistance`: the smaller, the nearer it has to be.
            let far = (m.width() * 2.0 + m.height()) / 3.0 * 64.0;
            let at = from_eye(m.at, m.at);
            if math::dot(at, at) < far * far && shows(at, 2.5 + m.width()) {
                let e = m.eye();
                models::mob(&mut mv.art, &mut mv.glass, m, eye, part, light(e));
            }
            // `GuardianRenderer`: its look is a ray, the brighter the nearer to its end.
            if matches!(m.species, Species::Guardian | Species::ElderGuardian) && m.count[0] > 0 {
                let t = (m.count[0] as f32 + part) / if m.species == Species::Guardian { 80.0 } else { 60.0 };
                let k = (t * t).min(1.0);
                let color = [(64.0 + k * 191.0) as u8, (32.0 + k * 191.0) as u8, (128.0 - k * 64.0) as u8, 200];
                let e = m.eye();
                let (a, b) = (from_eye(e, e), from_eye(m.aim, m.aim));
                let d: Vec3 = std::array::from_fn(|i| b[i] - a[i]);
                let l = math::dot(d, d).sqrt().max(0.1);
                // As seen from here it is always as wide.
                let n = [d[1] * a[2] - d[2] * a[1], d[2] * a[0] - d[0] * a[2], d[0] * a[1] - d[1] * a[0]];
                let n = n.map(|v| v / math::dot(n, n).sqrt().max(1e-3) * 0.09);
                for i in 0..l.ceil() as i32 {
                    let (p, q) = (i as f32 / l, ((i as f32 + 0.8) / l).min(1.0));
                    let c = [(p, 1.0), (p, -1.0), (q, -1.0), (q, 1.0)].map(|(t, s): (f32, f32)| std::array::from_fn(|k| a[k] + d[k] * t + n[k] * s));
                    models::card(&mut mv.glass, c, art::picture(Picture::White), color);
                }
            }
        }
        let tints = |at: [f64; 3]| -> [Vec3; 4] {
            let (x, z) = (at[0].floor() as i32, at[2].floor() as i32);
            let cell = ((z & 15) >> 2) * 4 + ((x & 15) >> 2);
            let t = w.column(x >> 4, z >> 4).map_or([[120, 190, 90]; 3], |c| c.tints[cell as usize]);
            let f = |c: [u8; 3]| c.map(|v| v as f32 / 255.0);
            [[1.0; 3], f(t[0]), f(t[1]), f(t[2])]
        };
        let uv = |tile: u16, uv: [u8; 2]| look.uv(tile, uv).map(|v| v as f32 / 65535.0);
        // What an enderman carries, a panda eats, an allay gathers, and the block in a cube of sulfur.
        for m in sim.mobs.iter().filter(|m| m.carries != 0 && m.held.is_none() && m.alive()) {
            let s = m.shown(part);
            let eye = sim.eye();
            let at: Vec3 = std::array::from_fn(|i| (s.at[i] - eye[i]) as f32);
            if !shows(at, 1.5) {
                continue;
            }
            let k = if m.baby() { 0.5 } else { 1.0 };
            let (before, up, size, nod) = match m.species {
                Species::Enderman => (0.77, 0.87, 0.5, 0.35),
                Species::SulfurCube => (0.0, 0.283 * m.size as f32, 0.5 * m.size as f32, 0.0),
                Species::Allay => (0.28, 0.22, 0.2, 0.0),
                Species::Panda if m.is(flag::SIT) => (0.65 * k, 0.6 * k, 0.5, 0.0),
                _ => continue,
            };
            let (sin, cos) = s.yaw.to_radians().sin_cos();
            let at = [at[0] - sin * before, at[1] + up, at[2] + cos * before];
            let turn = s.yaw.to_radians() + if m.species == Species::Enderman { std::f32::consts::FRAC_PI_4 } else { 0.0 };
            let f = Frame::EYE.at(at, [nod, turn, 0.0], size);
            let l = light(s.at);
            match art::flat(&self.blocks.get(m.carries).block) {
                Some(p) => _ = models::solid(&mut mv.art, p, &f, l),
                None => models::block(&mut mv.atlas, &look.states[self.blocks.shown(m.carries) as usize].quads, uv, tints(s.at), &f, l),
            }
        }
        for o in &sim.orbs {
            let mut at = from_eye(o.last, o.at);
            if !shows(at, 1.0) {
                continue;
            }
            at[1] += 0.175;
            // `ExperienceOrbRenderer`: green, now more yellow, now more blue.
            let t = (o.age as f32 + part) / 2.0;
            let glow = |off: f32, most: f32| (((t + off).sin() + 1.0) * most * 255.0) as u8;
            let color = [glow(0.0, 0.5), 255, glow(4.187_861, 0.1), 200];
            let c = models::facing(at, gaze, nod, 0.3);
            let sheet = art::picture(Picture::Orbs);
            let n = o.size() as u16;
            let quarter = sheet.2 / 4;
            let p = if pack::pack().is_some() { pack::Patch(sheet.0 + n % 4 * quarter, sheet.1 + n / 4 * quarter, quarter, quarter) } else { sheet };
            models::card(&mut mv.glass, c, p, color);
        }
        for f in &sim.falling {
            let mut at = from_eye(f.last, f.at);
            at[1] += 0.5;
            let mut l = light(f.at);
            // `TntRenderer`: it blinks, and swells at the last.
            let mut size = 0.98;
            if let Some(fuse) = f.fuse {
                let left = fuse as f32 - part + 1.0;
                size += (1.0 - left / 10.0).clamp(0.0, 1.0).powi(4) * 0.3;
                if fuse / 5 % 2 == 0 {
                    l = [2.5; 3];
                }
            }
            models::block(&mut mv.atlas, &look.states[f.id as usize].quads, uv, tints(f.at), &Frame::EYE.at(at, [0.0; 3], size), l);
        }
        for (id, corner) in sim.under_way(part, &self.stream) {
            let mid = corner.map(|v| v + 0.5);
            let at = from_eye(mid, mid);
            if shows(at, 1.5) {
                models::block(&mut mv.atlas, &look.states[id as usize].quads, uv, tints(mid), &Frame::EYE.at(at, [0.0; 3], 1.0), light(mid));
            }
        }
        for f in sim.fangs.iter().filter(|f| f.wait < 0) {
            let at = from_eye(f.at, f.at);
            if shows(at, 1.0) {
                let t = ((-f.wait - 1) as f32 + part) / 20.0;
                let small = if t > 0.9 { ((1.0 - t) / 0.1).max(0.0) } else { 1.0 };
                let space = models::space([at[0], at[1] + 1.5, at[2]], f.yaw).sized([small; 3]);
                models::thing(&mut mv.art, "evoker_fangs#main", "illager/evoker_fangs", &space, light(f.at), |p| models::fangs(p, t.clamp(0.0, 1.0)));
            }
        }
        for a in &sim.arrows {
            let at = from_eye(a.last, a.at);
            let v = a.velocity;
            // Some are things of their own shape, some a picture that always faces one.
            let yaw = (-v[0]).atan2(v[2]).to_degrees();
            let icon = match a.shot {
                Shot::Spit | Shot::Wind => {
                    let (model, skin) = if a.shot == Shot::Spit { ("llama_spit#main", "llama/llama_spit") } else { ("wind_charge#main", "projectiles/wind_charge") };
                    let turn = if a.shot == Shot::Wind { (a.age as f32 + part) * 20.0 } else { yaw };
                    models::thing(&mut mv.art, model, skin, &models::space(at, turn), light(a.at), |_| {});
                    continue;
                }
                Shot::Trident => {
                    things::thrown(&mut mv.art, at, if a.returns { v.map(|v| -v) } else { v }, light(a.at));
                    continue;
                }
                Shot::Arrow | Shot::Slow | Shot::Poison | Shot::Weak => None,
                Shot::Ice => Some("ice_ball"),
                // The thing itself.
                _ => Some(""),
            };
            if let Some(t) = icon {
                let s = if a.what.empty() { Thing::named(t).map_or_else(Default::default, |t| items::Stack::new(t.id(), 1)) } else { a.what };
                let c = models::facing(at, gaze, nod, 0.5);
                for (p, t) in art::layers(&s, "", art::State::default()).iter() {
                    models::card(&mut mv.art, c, p, models::tinted(models::mixed(light(a.at), t), 1.0, 255));
                }
                continue;
            }
            let l = math::dot(v, v).sqrt().max(1e-4);
            // The game's own arrow is a flat strip, this project's a square picture.
            let (long, high) = if pack::pack().is_some() { (0.45, 0.14) } else { (0.4, 0.16) };
            let d = v.map(|v| v / l * long);
            let flat = (d[0] * d[0] + d[2] * d[2]).sqrt().max(1e-4);
            let across = [-d[2] / flat * high, 0.0, d[0] / flat * high];
            for side in [across, [0.0, high, 0.0]] {
                let c = [(-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (1.0, 1.0)].map(|(p, q): (f32, f32)| std::array::from_fn(|i| at[i] + d[i] * p + side[i] * q));
                let p = match a.what.name() {
                    "spectral_arrow" => art::named("entity/projectiles/arrow_spectral"),
                    "tipped_arrow" => art::named("entity/projectiles/arrow_tipped"),
                    _ => None,
                };
                let p = p.map_or(art::picture(Picture::Arrow), |p| Patch(p.0, p.1, 16, 5));
                models::card(&mut mv.art, c, p, models::tinted(light(a.at), 1.0, 255));
            }
        }
        let own = self.camera > 0 && self.bench.is_none();
        let mut stage = things::Stage { mv: &mut *mv, w, sim, blocks: &self.blocks, look, eye, part, far: (self.radius * 16) as f32, light: &light, tints: &tints, charts: &charts, faces: 0.0, ahead, yaw: gaze, nod, outside: own, simple: self.simple, open };
        stage.all();
        // The player himself, where one does not look out of his eyes.
        let h = sim.human(part);
        if own && h.dead < 21.0 {
            let p = &sim.player;
            let spot = p.eye(part);
            stage.player(&h, from_eye(p.last, p.pos), spot, light(spot));
        }
        for p in &sim.particles {
            let at = from_eye(p.last, p.at);
            if !shows(at, 0.5) {
                continue;
            }
            let c = p.shade(part);
            let turn = p.roll[0] + (p.roll[1] - p.roll[0]) * part;
            let half = p.half(part);
            let corners = if p.ring() { models::laid(at, half) } else { models::facing_turned(at, gaze, nod, half * 2.0, turn) };
            let l = p.lit(light(p.at), part);
            let color = |t: Vec3| std::array::from_fn(|i| if i < 3 { (c[i] * l[i] * t[i] * 255.0).clamp(0.0, 255.0) as u8 } else { (c[3] * 255.0).clamp(0.0, 255.0) as u8 });
            match p.kind {
                Speck::Crumb(id, from) => {
                    let Some(q) = look.states[id as usize].quads.last() else { continue };
                    let color = color(tints(p.at)[q.hue()]);
                    let to = [(0, 0), (0, 32), (32, 32), (32, 0)];
                    mv.atlas.extend((0..4).map(|i| models::Vertex { pos: corners[i], uv: uv(q.tile, [from[0] + to[i].0, from[1] + to[i].1]), color }));
                }
                Speck::Scrap(item, from) => {
                    let Some(t) = Thing::of(horizon_vita_core::items::THINGS + item) else { continue };
                    let i = art::icon(t);
                    // A quarter of the picture, wherever it is.
                    let side = |full: u16, at: u8| (full / 4, (full as u32 * at as u32 / 64) as u16);
                    let ((w, x), (h, y)) = (side(i.2, from[0]), side(i.3, from[1]));
                    models::card(&mut mv.art, corners, Patch(i.0 + x, i.1 + y, w, h), color([1.0; 3]));
                }
                Speck::Bit(b) => {
                    // What can be seen through comes after the rest.
                    let into = if c[3] < 0.98 { &mut mv.glass } else { &mut mv.art };
                    models::card(into, corners, art::bit(b, p), color([1.0; 3]));
                }
            }
        }
        if self.bench.is_some() || sim.dead() {
            return;
        }
        if let Some(h) = sim.hit {
            let info = w.info(h.at[0], h.at[1], h.at[2]);
            let corner: Vec3 = std::array::from_fn(|i| (h.at[i] as f64 - eye[i]) as f32);
            if let Some(info) = info {
                outline(&mut mv.glass, corner, info.outline);
            }
            let cracked = sim.mining.filter(|m| m.at == h.at && sim.survival && m.progress > 0.02);
            if let (Some(m), Some(id)) = (cracked, w.block(h.at[0], h.at[1], h.at[2])) {
                let p = art::crack(m.progress);
                for q in look.states[id as usize].quads.iter() {
                    let pos: [Vec3; 4] = q.pos.map(|c| std::array::from_fn(|i| corner[i] + 0.5 + (c[i] as f32 / 32.0 - 0.5) * 1.004));
                    mv.glass.extend((0..4).map(|i| models::Vertex { pos: pos[i], uv: p.uv(q.uv[i][0] as f32 / 128.0, q.uv[i][1] as f32 / 128.0), color: [255; 4] }));
                }
            }
        }
        if own {
            return;
        }
        // The hands, and what they hold.
        let l = light(eye);
        let swing = sim.swing.at(part).clamp(0.0, 1.0);
        let lowered = self.sway.lowered(part);
        let (pitch, yaw) = (sim.player.pitch.to_degrees(), sim.view_yaw(part).to_degrees());
        let view = if self.bobbing { self.sway.view(part) } else { math::moved([0.0; 3]) };
        let hand = math::mul(&view, &self.sway.hand(part, pitch, yaw));
        let scoped = sim.zoom() < 0.5;
        let unseen = sim.ills.has(horizon_vita_core::effects::INVISIBLE);
        // What was in the hand goes down before the new thing comes up.
        let now = sim.inventory.hand();
        let main = match self.sway.item {
            0 => items::Stack::default(),
            i if i == now.item => now,
            i => items::Stack::new(i, 1),
        };
        let off = sim.inventory.off;
        for left in [true, false] {
            let s = if left { off } else { main };
            if scoped || left && s.empty() {
                continue;
            }
            let busy = sim.with_other == left;
            let (swing, lowered) = if left { (0.0, 0.0) } else { (swing, lowered) };
            let turned = |m: math::Mat4| math::mul(&hand, &if left { hand::mirrored(&m) } else { m });
            if s.empty() {
                // A map that is held with both hands has none of them free.
                if !unseen {
                    models::arm(&mut mv.hand_art, &math::mul(&hand, &hand::arm(swing, lowered)), l);
                }
                continue;
            }
            let name = items::name(&self.blocks, s.item);
            if let Some(id) = sim.map_of(&s) {
                let both = !left && off.empty();
                if both && !unseen {
                    let m = hand::under_chart(pitch, lowered, swing);
                    models::arm(&mut mv.hand_art, &math::mul(&hand, &m), l);
                    let from = mv.hand_art.len();
                    models::arm(&mut mv.hand_art, &math::mul(&hand, &math::mul(&math::sized([-1.0, 1.0, 1.0]), &m)), l);
                    // Seen in a mirror its faces run the other way round.
                    mv.hand_art[from..].as_chunks_mut::<4>().0.iter_mut().for_each(|q| q.reverse());
                }
                // Its words would be mirrored too: only its place is.
                let m = hand::chart(pitch, lowered, swing, both);
                let m = if left { math::mul(&math::moved([-1.27, 0.0, 0.0]), &m) } else { m };
                let f = Frame::EYE.then(&math::mul(&hand, &m));
                let place = charts.iter().find(|c| c.0 == id).map(|c| c.1);
                things::chart(&mut mv.hand_art, &f, place, &sim.marks(id), l, true);
                continue;
            }
            let eating = busy && sim.eating > 0;
            let ticks = if busy && sim.drawing > 0 { sim.drawing as f32 + part } else { 0.0 };
            let eaten = eating.then(|| {
                let whole = s.info().map_or(hand::MEAL, |i| i.eats.max(1) as f32);
                let left = whole - sim.eating as f32 - part + 1.0;
                (left / whole, left)
            });
            let rest = hand::item(swing, lowered, eaten);
            let hold = turned(match name.as_str() {
                "bow" if ticks > 0.0 => hand::drawn(lowered, ticks),
                "crossbow" if ticks > 0.0 => hand::wound(lowered, ticks, ticks / horizon_vita_core::sim::winding(&s)),
                "crossbow" if !s.more.get().inside.is_empty() && !left => hand::loaded(&rest),
                "trident" if ticks > 0.0 => hand::raised(lowered, ticks),
                "brush" if ticks > 0.0 => spear::brushed(lowered, 10.0 - ticks % 10.0),
                n => match Spear::of(n) {
                    Some(s) if ticks > 0.0 => spear::raised(s, ticks, sim.ticks.wrapping_sub(sim.met) as f32 + part),
                    Some(_) if sim.swing.jab => spear::jabbed(lowered, swing),
                    _ => rest,
                },
            });
            if pack::pack().is_some() && name == "shield" {
                things::shield(&mut mv.hand_art, &math::mul(&hand, &math::mul(&hand_place(left, swing, lowered), &hand::shield(left, ticks > 0.0))), l);
                continue;
            }
            if pack::pack().is_some() && name == "trident" {
                things::trident(&mut mv.hand_art, &math::mul(&hold, &hand::trident(left)), l);
                continue;
            }
            let block = self.blocks.get(if Thing::of(s.item).is_some() { 0 } else { s.item }).block;
            let cast = sim.hook.is_some() && (!left || main.name() != "fishing_rod");
            let layers = art::layers(&s, block, art::State { dial: sim.dial(&s, None), drawn: ticks as i32, cast });
            let l = if layers.foil { let t = (sim.ticks as f32 * 0.09).sin() * 0.12; [l[0] * (1.05 + t), l[1] * 0.9, l[2] * (1.2 + t)] } else { l };
            if layers.first().is_none() {
                let f = Frame::EYE.then(&math::mul(&hold, &View::of(&name, Where::Hand, true).all()));
                models::block(&mut mv.hand_atlas, &look.states[self.blocks.shown(s.item) as usize].quads, uv, tints(eye), &f, l);
                models::far_first(&mut mv.hand_atlas);
                things::held_banner(&mut mv.hand_art, &s, &f, l);
                continue;
            }
            // A spear is longer in the hand than in the bag.
            let long = if name.ends_with("_spear") { art::named(&format!("item/{name}_in_hand")) } else { None };
            let f = Frame::EYE.then(&math::mul(&hold, &View::of(&name, Where::Hand, false).all()));
            let lamp = math::view(sim.view_yaw(part), sim.player.pitch);
            match long {
                Some(p) => models::extruded(&mut mv.hand_art, p, &f, &lamp, l),
                None => layers.iter().for_each(|(p, c)| models::extruded(&mut mv.hand_art, p, &f, &lamp, models::mixed(l, c))),
            }
        }
    }

    /// How many of the scenes there are here.
    pub fn scenes(&self) -> usize {
        if self.stream.makes() { ORDER.len() } else { ORDER.len() - 2 }
    }
    pub fn start_bench(&mut self) {
        self.report.clear();
        self.screen = Screen::Play;
        (self.hint, self.lag, self.act) = (0.0, 0.0, Act::default());
        let start = self.start;
        let sim = self.idle(start);
        let before = std::mem::replace(&mut self.sim, sim);
        self.bench = Some(Bench {
            scene: ORDER[0],
            turn: 0,
            time: 0.0,
            ticks: 0,
            seen: Default::default(),
            asked: 0,
            blown: None,
            laid: None,
            plan: Default::default(),
            sources: Vec::new(),
            meshing: (0, 0.0),
            lacks: Vec::new(),
            memory: 0.0,
            runs: Vec::new(),
            made: Default::default(),
            start,
            frames: Vec::new(),
            csv: "scene,frame_ms,cpu_ms,tick_ms,sections,draws,quads,land_ms,things_ms,drawing_ms,second_half,far\n".into(),
            before,
        });
    }

    /// A game where mobs hunt, but nothing they do lasts.
    fn idle(&self, start: [f64; 3]) -> Sim {
        let mut sim = Sim::new(start, self.header.yaw);
        (sim.survival, sim.wild, sim.clock_runs, sim.still, sim.player.flying) = (true, false, false, true, true);
        sim
    }
    /// Goes on from a scene, for a look at it.
    #[cfg(not(target_os = "vita"))]
    pub fn bench_from(&mut self, scene: usize) {
        if let (Some(b), Some(turn)) = (&mut self.bench, ORDER.iter().position(|s| *s == scene)) {
            (b.scene, b.turn) = (scene, turn);
        }
    }

    /// The height of the highest block one can stand on.
    fn top(&self, x: i32, z: i32) -> i32 {
        let (lo, hi) = self.stream.heights();
        (lo..hi).rev().find(|&y| self.stream.info(x, y, z).is_some_and(|i| !i.boxes.is_empty())).unwrap_or(64)
    }
    /// The scenes where the land changes, played by the real rules. All of it is taken back afterwards.
    fn play_out(&mut self, dt: f32) {
        let Some(b) = &mut self.bench else { return };
        let scene = b.scene;
        if b.ticks == 0 {
            b.ticks = 1;
            // Where the scene has put the player: the land follows them.
            self.sim = b.before.sketch(self.sim.player.pos, self.header.yaw);
            let s = &mut self.sim;
            (s.survival, s.wild, s.clock_runs, s.time, s.player.flying) = (true, scene >= ALL, scene >= ALL, 1000, true);
            self.stream.hold();
            self.set_up();
        }
        self.lag += dt;
        while self.lag >= TICK {
            self.lag -= TICK;
            self.stage();
            (self.sim.health, self.sim.hurt) = (20.0, 10);
            let held = self.sim.player.clone();
            let begin = std::time::Instant::now();
            self.sim.tick(&mut self.stream, &Input::default(), &Act::default());
            self.ticking += begin.elapsed().as_secs_f32();
            self.sim.player = held;
            let Some(b) = &mut self.bench else { return };
            b.ticks += 1;
            if let Some((from, (x, z))) = b.blown.take_if(|_| !self.sim.blasting()) {
                self.stream.time(from, (0..9).map(|i| (x + i % 3 - 1, z + i / 3 - 1)));
            }
        }
    }
    /// What a scene has to have around it, a few blocks a tick so that nothing stands still for it.
    fn set_up(&mut self) {
        let Some(b) = &self.bench else { return };
        let (scene, [x, y, z]) = (b.scene, b.start.map(|v| v.floor() as i32));
        let id = |name: &str| self.blocks.state(name).unwrap_or(0);
        let (mut plan, mut sources) = (Vec::new(), Vec::new());
        match scene {
            CIRCUIT => {
                // Six lines of redstone with a lamp at the end on a floor before the player, and four springs beside it.
                let spots = || (0..11).flat_map(|j| (0..17).map(move |i| (x - 8 + i, z + 4 + j)));
                let y = spots().map(|(x, z)| self.top(x, z)).max().unwrap_or(y) + 1;
                plan.extend(spots().map(|(x, z)| ([x, y, z], id("stone"))));
                for j in 0..6 {
                    let z = z + 4 + j * 2;
                    plan.extend((1..16).map(|i| ([x - 8 + i, y + 1, z], id("redstone_wire"))));
                    plan.push(([x + 8, y + 1, z], id("redstone_lamp")));
                    sources.push([x - 8, y + 1, z]);
                }
                plan.extend([[x - 11, y + 3, z + 5], [x + 11, y + 3, z + 5], [x - 11, y + 3, z + 13], [x + 11, y + 3, z + 13]].map(|p| (p, id("water[level=0]"))));
            }
            RAIN => {
                for i in 0..24 {
                    let a = i as f64 * 2.399;
                    let r = 4.0 + (i % 5) as f64 * 1.5;
                    let (x, z) = (x + (a.cos() * r) as i32, z + (a.sin() * r) as i32);
                    plan.push(([x, self.top(x, z) + 1, z], id(["torch", "campfire", "soul_torch"][i % 3])));
                }
            }
            _ => {}
        }
        if let Some(b) = &mut self.bench {
            (b.plan, b.sources) = (plan.into(), sources);
        }
    }
    /// What happens in a tick of a scene.
    fn stage(&mut self) {
        let Some(b) = &mut self.bench else { return };
        let (n, yaw) = (b.ticks, self.sim.player.yaw as f64);
        let ahead = |far: f64| [b.start[0] - yaw.sin() * far, b.start[2] + yaw.cos() * far].map(|v| v.floor() as i32);
        for _ in 0..12 {
            let Some((p, id)) = b.plan.pop_front() else { break };
            self.sim.change(&mut self.stream, p, id);
        }
        match b.scene {
            // Four a second, there and gone again.
            PLACING if n.is_multiple_of(5) && !self.stream.timing() => {
                b.asked += 1;
                let (p, id) = match b.laid.take() {
                    Some(p) => (p, 0),
                    None => {
                        let [x, z] = ahead(5.0);
                        let p = [x, self.top(x, z) + 1, z];
                        (p, self.blocks.state("stone").unwrap_or(0))
                    }
                };
                let from = std::time::Instant::now();
                self.sim.change(&mut self.stream, p, id);
                self.stream.time(from, [(p[0] >> 4, p[2] >> 4)]);
                if let Some(b) = self.bench.as_mut().filter(|_| id != 0) {
                    b.laid = Some(p);
                }
            }
            BLASTS if n % 60 == 20 => {
                b.asked += 1;
                self.sim.burst = BURSTS[b.late() as usize];
                let [x, z] = ahead(10.0);
                let at = [x as f64 + 0.5, self.top(x, z) as f64 + 1.0, z as f64 + 0.5];
                // What lies about from the last one is not to weigh on this one.
                self.sim.drops.clear();
                let from = std::time::Instant::now();
                self.sim.explode(&mut self.stream, at, 4.0);
                self.ticking += from.elapsed().as_secs_f32();
                if let Some(b) = &mut self.bench {
                    b.blown = Some((from, (x >> 4, z >> 4)));
                }
            }
            // Each line by itself, twice a second.
            CIRCUIT if b.plan.is_empty() => {
                for (i, &p) in b.sources.iter().enumerate().filter(|(i, _)| (n + *i as u32 * 2).is_multiple_of(10)) {
                    let on = (n + i as u32 * 2) / 10 % 2 == 0;
                    self.sim.change(&mut self.stream, p, if on { self.blocks.state("redstone_block").unwrap_or(0) } else { 0 });
                }
            }
            RAIN => {
                let w = &mut self.sim.weather;
                (w.raining, w.rain, w.until) = (true, 1.0, [100_000; 2]);
            }
            _ => {}
        }
    }

    fn play_bench(&mut self, dt: f32) {
        let Some(b) = &mut self.bench else { return };
        b.time += dt;
        let (t, tau) = (b.time, std::f64::consts::TAU);
        let p = &mut self.sim.player;
        let (start, scene) = (b.start, b.scene);
        match scene {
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
            2 => {
                p.pos = [start[0], start[1] + 60.0, start[2]];
                (p.yaw, p.pitch) = (t * 0.4, 0.75);
            }
            3 | 4 => {
                p.pos = [start[0], start[1] + 3.0, start[2]];
                (p.yaw, p.pitch) = (t * 0.6, 0.3);
            }
            PLACING | RAIN => {
                p.pos = [start[0], start[1] + 1.0, start[2]];
                (p.yaw, p.pitch) = (t * 0.6, 0.35);
            }
            BLASTS => {
                p.pos = [start[0], start[1] + 4.0, start[2]];
                // From one hole to the next, a step for each explosion.
                (p.yaw, p.pitch) = ((b.ticks / 60) as f32 * 2.399 % tau as f32, 0.45);
            }
            CIRCUIT => {
                p.pos = [start[0], start[1] + 6.0, start[2]];
                (p.yaw, p.pitch) = (0.0, 0.4);
            }
            ALL => {
                // As fast as one runs, in a circle over the land.
                let angle = t as f64 * 5.6 / 40.0;
                let [x, z] = [start[0] + 40.0 * angle.sin(), start[2] + 40.0 * (1.0 - angle.cos())];
                let y = p.pos[1];
                p.pos = [x, y, z];
                (p.yaw, p.pitch) = ((angle as f32 - std::f32::consts::FRAC_PI_2).rem_euclid(tau as f32), 0.15);
                let floor = self.top(x.floor() as i32, z.floor() as i32) as f64 + 1.0;
                self.sim.player.pos[1] += (floor - y) * (dt as f64 * 6.0).min(1.0);
            }
            WALK => {
                self.stream.keep = false;
                let at = [start[0] + FAR_OUT + t as f64 * 4.317, p.pos[1], start[2]];
                (p.pos, p.yaw, p.pitch) = (at, -std::f32::consts::FRAC_PI_2, 0.1);
                let floor = self.top(at[0].floor() as i32, at[2].floor() as i32) as f64 + 1.0;
                self.sim.player.pos[1] += (floor - at[1]) * (dt as f64 * 4.0).min(1.0);
                if t as usize > self.bench.as_ref().map_or(0, |b| b.lacks.len()) {
                    let lacks = self.stream.lacks(self.center(), self.radius);
                    if let Some(b) = &mut self.bench {
                        b.lacks.push(lacks);
                    }
                }
            }
            _ => {
                self.stream.keep = false;
                // Standing still, as it is about how fast the land comes.
                p.pos = [start[0] + FAR_OUT, 130.0, start[2]];
                (p.yaw, p.pitch) = (t * 0.2, 0.6);
            }
        }
        let p = &mut self.sim.player;
        p.last = p.pos;
        if scene > MAKING {
            self.play_out(dt);
        }
        if matches!(scene, 3 | 4) {
            if self.sim.mobs.is_empty() {
                // First as in every version, then as many as there are about at most.
                let all: Vec<(Species, f64)> = if scene == 3 { (0..40).map(|i| (Species::ALL[i % 7], 5.0 + (i % 7) as f64 * 2.2)).collect() } else { (0..Species::ALL.len() * 2).map(|i| (Species::ALL[i / 2], 7.0 + (i * 37 % 60) as f64)).collect() };
                for (i, (s, r)) in all.into_iter().enumerate() {
                    let a = i as f64 * 2.399;
                    let (x, z) = (start[0] + a.cos() * r, start[2] + a.sin() * r);
                    let y = self.top(x.floor() as i32, z.floor() as i32);
                    self.sim.birth(s, [x, y as f64 + 1.0, z], false);
                }
            }
            // Nobody dies of it.
            self.sim.mobs.iter_mut().for_each(|m| m.health = m.most);
            self.lag += dt;
            while self.lag >= TICK {
                self.lag -= TICK;
                (self.sim.health, self.sim.hurt) = (20.0, 10);
                let held = self.sim.player.clone();
                let start = std::time::Instant::now();
                self.sim.tick(&mut self.stream, &Input::default(), &Act::default());
                self.ticking += start.elapsed().as_secs_f32();
                self.sim.player = held;
            }
        }
        let Some(b) = &mut self.bench else { return };
        if b.time < lasts(b.scene) {
            return;
        }
        let mut frames: Vec<f32> = b.frames.iter().map(|f| f.whole * 1000.0).collect();
        for f in &b.frames {
            let ms = [f.land, f.things, f.drawing].map(|t| t * 1000.0);
            b.csv += &format!("{},{:.2},{:.2},{:.2},{},{},{},{:.2},{:.2},{:.2},{},{}\n", b.scene, f.whole * 1000.0, f.cpu * 1000.0, f.ticks * 1000.0, f.stats.sections, f.stats.draws, f.stats.quads, ms[0], ms[1], ms[2], f.late as u8, f.stats.far);
        }
        frames.sort_by(f32::total_cmp);
        let n = b.frames.len().max(1) as f32;
        let mean = frames.iter().sum::<f32>() / n;
        let worst = &frames[frames.len() - (frames.len() / 100).max(1).min(frames.len())..];
        let low = worst.iter().sum::<f32>() / worst.len().max(1) as f32;
        let each = |f: fn(&Sample) -> f32| b.frames.iter().map(f).sum::<f32>() / n;
        let (cpu, quads, draws) = (each(|f| f.cpu * 1000.0), each(|f| f.stats.quads as f32), each(|f| f.stats.draws as f32));
        let line = format!("{:<20} {:>5.1} FPS  1% low {:>5.1}  CPU {:>4.1} ms  {:>3.0} draws  {:>5.0} quads", SCENES[b.scene], 1000.0 / mean, 1000.0 / low, cpu, draws, quads);
        platform::log(&line);
        self.report.push(line);
        let memory = platform::memory() as f32 / 1e6;
        let parts = format!("  of the CPU's time: land {:.1}  ticks {:.1}  things {:.1}  drawing {:.1} ms; memory {memory:.0} MB", each(|f| f.land * 1000.0), each(|f| f.ticks * 1000.0), each(|f| f.things * 1000.0), each(|f| f.drawing * 1000.0));
        b.memory = b.memory.max(memory);
        platform::log(&parts);
        b.csv += &format!("# {}:{parts}\n", SCENES[b.scene]);
        let spread = |all: &mut Vec<f32>| {
            all.sort_by(f32::total_cmp);
            let at = |p: f32| all.get(((all.len() as f32 - 1.0) * p) as usize).map_or(0.0, |t| t * 1000.0);
            [at(0.5), at(0.9), at(1.0)]
        };
        let longest = |late: bool| b.frames.iter().filter(|f| f.late == late).map(|f| f.whole * 1000.0).fold(0.0, f32::max);
        let mut more = Vec::new();
        match b.scene {
            PLACING => {
                let [half, most, all] = spread(&mut b.seen[0]);
                let (sections, seconds) = (self.stream.meshing.0 - b.meshing.0, self.stream.meshing.1 - b.meshing.1);
                more.push(format!("  seen after {half:.0} ms, nine in ten {most:.0}, longest {all:.0}, {} of {}; a section meshes in {:.1} ms", b.seen[0].len(), b.asked, seconds * 1000.0 / sections.max(1) as f32));
            }
            BLASTS => {
                let ([few, _, few_all], [once, _, once_all]) = (spread(&mut b.seen[0]), spread(&mut b.seen[1]));
                more.push(format!("  hole seen after {few:.0} ms ({few_all:.0}), at once {once:.0} ({once_all:.0}); longest frame {:.0} and {:.0} ms", longest(false), longest(true)));
            }
            MAKING => {
                let ((n, grounds, s), old) = (self.stream.made(), b.made);
                let (n, grounds) = (n - old.0, grounds - old.1);
                let each = |i: usize, n: usize| (s[i] - old.2[i]) * 1000.0 / n.max(1) as f32;
                more.push(format!("  {n} columns of new land in {:.0} s, {grounds} grounds", lasts(MAKING)));
                more.push(format!("  ground {:.0} ms, furnishing {:.0} ms, light {:.0} ms", each(0, grounds), each(1, n), each(2, n)));
            }
            WALK => {
                let n = b.lacks.len().max(1) as f32;
                let (all, most) = b.lacks.iter().fold((0, 0), |s, l| (s.0 + l.0, s.1.max(l.0)));
                let (sum, least) = b.lacks.iter().fold((0, i32::MAX), |s, l| (s.0 + l.1, s.1.min(l.1)));
                more.push(format!("  chunks lacking: {:.0} on average, at most {most}; the nearest {:.1} off, at least {least}", all as f32 / n, sum as f32 / n));
            }
            _ => {}
        }
        for line in more {
            platform::log(&line);
            self.report.push(line);
        }
        let changed = b.scene > MAKING;
        (b.turn, b.time, b.ticks, b.asked) = (b.turn + 1, 0.0, 0, 0);
        (b.made, b.meshing, b.seen, b.blown, b.laid) = (self.stream.made(), self.stream.meshing, Default::default(), None, None);
        b.frames.clear();
        self.sim.mobs.clear();
        let (turn, start, memory) = (b.turn, b.start, b.memory);
        if changed {
            self.stream.undo();
            self.sim = self.idle(start);
        }
        if turn == self.scenes() {
            self.report.push(format!("memory in use, at most: {memory:.0} MB"));
            platform::log(&format!("terrain on the GPU: {:.1} MB", self.render.weight() as f32 / 1e6));
            let [read, packed, written] = self.stream.card_times().map(|(n, s)| (n, s * 1000.0 / n.max(1) as f32));
            platform::log(&format!("card: {} columns read in {:.1} ms each, {} packed in {:.1} ms, {} writes of {:.0} ms", read.0, read.1, packed.0, packed.1, written.0, written.1));
            self.end_bench(true);
        } else if let Some(b) = &mut self.bench {
            b.scene = ORDER[turn];
        }
    }

    fn end_bench(&mut self, finished: bool) {
        let Some(mut b) = self.bench.take() else { return };
        self.sim = b.before;
        let (me, near) = (self.center(), self.radius + 2);
        self.sim.runs.extend(b.runs.into_iter().filter(|p| ((p[0] >> 4) - me.0).abs().max(((p[2] >> 4) - me.1).abs()) <= near));
        self.lag = 0.0;
        self.stream.undo();
        self.stream.keep = true;
        if !finished {
            self.report.clear();
            return;
        }
        let name = format!("bench-r{}.csv", self.radius);
        // The summary goes along with the frames.
        self.report.push(platform::gpu().into());
        self.report.iter().for_each(|l| b.csv += &format!("# {l}\n"));
        let saved = match platform::save(&name, b.csv.as_bytes()) {
            Ok(path) => format!("Saved {path}"),
            Err(e) => format!("Not saved: {e}"),
        };
        self.report.insert(0, format!("Benchmark, {} chunks{}, {}% of the mobs", self.radius, if self.afar > self.radius { format!(" and far land to {}", self.afar) } else { String::new() }, self.sim.density));
        self.report.push(saved);
        self.report.push("Circle closes".into());
        self.screen = Screen::Report;
    }
    #[cfg(not(target_os = "vita"))]
    pub fn benching(&self) -> bool {
        self.bench.is_some()
    }
}

/// The edges of a box as thin dark bars.
fn outline(out: &mut Vec<models::Vertex>, corner: Vec3, b: [f32; 6]) {
    let lo: Vec3 = std::array::from_fn(|i| corner[i] + b[i] - 0.002);
    let hi: Vec3 = std::array::from_fn(|i| corner[i] + b[i + 3] + 0.002);
    // As thick on the screen from near and far.
    let mid: Vec3 = std::array::from_fn(|i| (lo[i] + hi[i]) / 2.0);
    let t = (math::dot(mid, mid).sqrt() * 0.0022).clamp(0.002, 0.012);
    for axis in 0..3 {
        let (a, c) = ((axis + 1) % 3, (axis + 2) % 3);
        for (p, q) in [(lo[a], lo[c]), (lo[a], hi[c]), (hi[a], lo[c]), (hi[a], hi[c])] {
            let (mut from, mut to) = (lo, hi);
            (from[a], to[a], from[c], to[c]) = (p - t, p + t, q - t, q + t);
            models::plain(out, from, to, [0, 0, 0, 150]);
        }
    }
}

/// The line that tells how to begin.
pub const HINT: (&str, [u8; 4]) = ("Start menu   Triangle items   R break   L place", YELLOW);

/// Where the hand is with a blow, for what has a place of its own in each hand.
fn hand_place(left: bool, swing: f32, lowered: f32) -> math::Mat4 {
    let m = hand::item(swing, lowered, None);
    if left { hand::mirrored(&m) } else { m }
}
