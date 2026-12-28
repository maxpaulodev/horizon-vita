//! Land that nobody has seen yet, made while the game runs. A column goes through four stages, each of which needs the
//! one before in the columns around it: bare ground; its trees, ores and buildings, which reach into the neighbours;
//! finished blocks, once all neighbours have theirs; and light. Threads of their own do it, behind the ones that
//! read and mesh, so that digging never waits for it.
use crate::stream::{At, Map, Set};
use horizon_vita_core::blocks::Blocks;
use horizon_vita_core::finish::Finisher;
use horizon_vita_core::format::Column;
use horizon_vita_core::rules::Rules;
use horizon_vita_core::sim::{Answer, Quest};
use horizon_vita_land::{Ground, Land, Maker, Source, tables};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

/// What makes the land: the tables' folder, the seed, and the world file's blocks with what they do to light.
pub struct Recipe {
    pub tables: PathBuf,
    pub seed: i64,
    pub blocks: Arc<Blocks>,
    pub optics: Vec<(u8, u8)>,
    /// The rules of blocks, which are told what grows once the tables are read.
    pub rules: Option<Arc<Rules>>,
}

type Nine = Box<[Ground; 9]>;
enum Job {
    Ground(At),
    /// The middle one of nine, and those of them it is the last to reach into.
    Furnish(At, Nine, [bool; 9]),
    /// Blocks of a column that was finished before and let go since.
    Again(At, Box<Ground>),
    Light([Arc<Column>; 9]),
    /// Where the nearest of some structure stands.
    Seek(Quest),
}
enum Done {
    Open,
    Failed(String),
    Ground(At, Box<Ground>),
    Furnish(At, Nine, Vec<Column>),
    Again(At, Box<Ground>, Column),
    Light(Column),
    Found(Quest, Answer),
}
#[derive(Default)]
struct Queue {
    jobs: Mutex<VecDeque<Job>>,
    wake: Condvar,
}

enum Stage {
    Asked,
    Here(Box<Ground>),
    /// Being worked on together with a neighbour.
    Out,
}

/// What the world has at a place.
pub enum Place {
    Ready(Arc<Column>),
    /// Nothing yet: it is to be made.
    New,
    /// Still being read, or not even asked for.
    Unknown,
}

pub struct Making {
    queue: Arc<Queue>,
    done: Receiver<(Done, f32)>,
    open: bool,
    grounds: Map<Stage>,
    furnished: Set,
    /// All blocks there, no light yet.
    finished: Map<Arc<Column>>,
    lighting: Set,
    under_way: usize,
    center: At,
    /// Whether there may be something to do that there was not before.
    stirred: bool,
    /// Columns made, and the seconds each stage took.
    pub count: usize,
    spent: [f32; 3],
    /// The same since the start, for the benchmark: grounds made, and the seconds for ground, furnishing and light.
    pub grounds_made: usize,
    pub seconds: [f32; 3],
    /// Answers nobody has taken yet.
    pub found: Vec<(Quest, Answer)>,
}

/// One on each core a game may use: the third fills what the game itself leaves of the first.
const THREADS: usize = 3;
/// One for each thread to work on and one to go on with.
const IN_FLIGHT: usize = 2 * THREADS;
/// Columns that are worked towards at once.
const AHEAD: usize = 12;
/// The generator goes deep where a building has many rooms.
const STACK: usize = 1 << 20;

fn around(at: At) -> impl Iterator<Item = At> {
    (0..9).map(move |i| (at.0 + i % 3 - 1, at.1 + i / 3 - 1))
}

impl Making {
    pub fn start(recipe: Recipe) -> std::io::Result<Self> {
        let queue = Arc::new(Queue::default());
        let (send, done) = channel();
        let q = queue.clone();
        // The first thread reads the tables, then brings the others up.
        std::thread::Builder::new().name("land 0".into()).stack_size(STACK).spawn(move || {
            crate::platform::pin_maker(0);
            let begin = Instant::now();
            let open = Source::read(&recipe.tables, recipe.rules.as_ref().map(|r| r.registry)).and_then(|source| {
                let read = begin.elapsed().as_secs_f32();
                let land = Land::new(&source, &recipe.blocks, &tables::tints(&recipe.tables)?, recipe.seed)?;
                if let Some((rules, features)) = recipe.rules.as_ref().zip(source.features()) {
                    rules.blocks.set_live_features(features);
                }
                crate::platform::log(&format!("land: tables read in {read:.1} s, ready after {:.1} s", begin.elapsed().as_secs_f32()));
                Ok(Arc::new(land))
            });
            let land = match open {
                Ok(l) => l,
                Err(e) => {
                    let _ = send.send((Done::Failed(e), 0.0));
                    return;
                }
            };
            let optics = Arc::new(recipe.optics);
            for i in 1..THREADS {
                let (q, send, land, optics) = (q.clone(), send.clone(), land.clone(), optics.clone());
                let more = std::thread::Builder::new().name(format!("land {i}")).stack_size(STACK).spawn(move || {
                    crate::platform::pin_maker(i);
                    work(&q, &send, land.maker(), &optics)
                });
                if let Err(e) = more {
                    crate::platform::log(&format!("land: thread {i}: {e}"));
                }
            }
            let _ = send.send((Done::Open, 0.0));
            work(&q, &send, land.maker(), &optics)
        })?;
        Ok(Self {
            queue,
            done,
            open: false,
            grounds: Map::default(),
            furnished: Set::default(),
            finished: Map::default(),
            lighting: Set::default(),
            under_way: 0,
            center: (0, 0),
            stirred: true,
            count: 0,
            spent: [0.0; 3],
            grounds_made: 0,
            seconds: [0.0; 3],
            found: Vec::new(),
        })
    }

    /// Something has changed in what the world has.
    pub fn stir(&mut self) {
        self.stirred = true;
    }

    #[cfg(not(target_os = "vita"))]
    pub fn stat(&self) -> String {
        let here: Vec<[usize; 6]> = self.grounds.values().filter_map(|g| if let Stage::Here(g) = g { Some(g.bytes()) } else { None }).collect();
        let sum: Vec<usize> = (0..6).map(|i| here.iter().map(|b| b[i]).sum::<usize>() / here.len().max(1)).collect();
        format!("{} grounds of {sum:?} bytes, {} finished, {} under way", self.grounds.len(), self.finished.len(), self.under_way)
    }
    /// Has one of the makers look for a structure; `false` while they are not ready.
    pub fn seek(&mut self, q: Quest) -> Option<Quest> {
        if !self.open {
            return Some(q);
        }
        self.queue.jobs.lock().unwrap().push_front(Job::Seek(q));
        self.queue.wake.notify_one();
        None
    }
    /// Takes what is done and hands out more. `beyond` tells how far a place, seen from
    /// the center, lies outside what is ever wanted. `wanted` are the places to make, nearest first, asked for only when
    /// there is room for more work. Gives finished columns, or why there will never be any.
    pub fn update<W: Iterator<Item = At>>(&mut self, center: At, beyond: impl Fn(At) -> i32, wanted: impl FnOnce() -> W, world: impl Fn(At) -> Place) -> Result<Vec<Column>, String> {
        let mut made = Vec::new();
        while let Ok((done, seconds)) = self.done.try_recv() {
            self.stirred = true;
            match &done {
                Done::Ground(..) => {
                    self.grounds_made += 1;
                    self.seconds[0] += seconds;
                }
                Done::Furnish(..) => self.seconds[1] += seconds,
                Done::Light(_) => self.seconds[2] += seconds,
                _ => {}
            }
            match done {
                Done::Open => {
                    self.open = true;
                    continue;
                }
                Done::Failed(e) => return Err(e),
                // It was not among the work that is counted.
                Done::Found(q, a) => {
                    self.found.push((q, a));
                    continue;
                }
                Done::Ground(at, g) => {
                    self.grounds.insert(at, Stage::Here(g));
                    self.spent[0] += seconds;
                }
                Done::Furnish(at, nine, columns) => {
                    self.furnished.insert(at);
                    for (at, g) in around(at).zip(*nine) {
                        self.grounds.insert(at, Stage::Here(Box::new(g)));
                    }
                    for c in columns {
                        self.finished.insert((c.x, c.z), Arc::new(c));
                    }
                    self.spent[1] += seconds;
                }
                Done::Again(at, g, c) => {
                    self.grounds.insert(at, Stage::Here(g));
                    self.finished.insert(at, Arc::new(c));
                }
                Done::Light(c) => {
                    self.lighting.remove(&(c.x, c.z));
                    // The world has it now.
                    self.finished.remove(&(c.x, c.z));
                    made.push(c);
                    self.count += 1;
                    self.spent[2] += seconds;
                    if self.count.is_multiple_of(100) {
                        let [ground, furnish, light] = self.spent.map(|s| s * 10.0);
                        crate::platform::log(&format!("land: {} columns; the last 100 took {ground:.0} + {furnish:.0} + {light:.0} ms each; {} grounds, {} unlit", self.count, self.grounds.len(), self.finished.len()));
                        self.spent = [0.0; 3];
                    }
                }
            }
            self.under_way -= 1;
        }
        if center != self.center {
            self.center = center;
            self.stirred = true;
            self.tidy(beyond, &world);
        }
        if !self.open || !self.stirred || self.under_way >= IN_FLIGHT || !made.is_empty() {
            return Ok(made);
        }
        let mut jobs = Vec::new();
        for at in wanted().take(AHEAD) {
            if self.under_way + jobs.len() >= IN_FLIGHT {
                break;
            }
            self.towards(at, &world, &mut jobs);
        }
        // Until something else is done there is nothing more to find.
        self.stirred = self.under_way + jobs.len() >= IN_FLIGHT;
        if !jobs.is_empty() {
            self.under_way += jobs.len();
            self.queue.jobs.lock().unwrap().extend(jobs);
            self.queue.wake.notify_all();
        }
        Ok(made)
    }

    /// The next steps to a lit column.
    fn towards(&mut self, at: At, world: &impl Fn(At) -> Place, jobs: &mut Vec<Job>) {
        if self.lighting.contains(&at) {
            return;
        }
        let mut nine = Vec::with_capacity(9);
        for n in around(at) {
            match world(n) {
                Place::Ready(c) => nine.push(c),
                Place::Unknown => {}
                Place::New => match self.finished.get(&n) {
                    Some(c) => nine.push(c.clone()),
                    None => self.finish(n, world, jobs),
                },
            }
        }
        if let Ok(nine) = nine.try_into() {
            self.lighting.insert(at);
            jobs.push(Job::Light(nine));
        }
    }
    fn finish(&mut self, at: At, world: &impl Fn(At) -> Place, jobs: &mut Vec<Job>) {
        let mut bare = around(at).filter(|n| !self.furnished.contains(n)).peekable();
        if bare.peek().is_some() {
            let bare: Vec<At> = bare.collect();
            bare.into_iter().for_each(|n| self.furnish(n, world, jobs));
        } else if let Some(Stage::Here(_)) = self.grounds.get(&at)
            && let Some(Stage::Here(g)) = self.grounds.insert(at, Stage::Out)
        {
            jobs.push(Job::Again(at, g));
        }
    }
    fn furnish(&mut self, at: At, world: &impl Fn(At) -> Place, jobs: &mut Vec<Job>) {
        let mut all = true;
        for n in around(at) {
            match self.grounds.get(&n) {
                Some(Stage::Here(_)) => {}
                Some(_) => all = false,
                None => {
                    all = false;
                    self.grounds.insert(n, Stage::Asked);
                    jobs.push(Job::Ground(n));
                }
            }
        }
        if !all {
            return;
        }
        let nine: Vec<Ground> = around(at).filter_map(|n| match self.grounds.insert(n, Stage::Out) {
            Some(Stage::Here(g)) => Some(*g),
            _ => None,
        }).collect();
        let Ok(nine) = <[Ground; 9]>::try_from(nine) else { unreachable!("all nine are here") };
        let mut last = [false; 9];
        for (last, n) in last.iter_mut().zip(around(at)) {
            *last = !self.finished.contains_key(&n) && matches!(world(n), Place::New) && around(n).all(|m| m == at || self.furnished.contains(&m));
        }
        jobs.push(Job::Furnish(at, Box::new(nine), last));
    }

    /// Lets go of what is far away, or done with.
    fn tidy(&mut self, beyond: impl Fn(At) -> i32, world: &impl Fn(At) -> Place) {
        let center = self.center;
        let away = |at: At| beyond((at.0 - center.0, at.1 - center.1));
        let near = |at: &At, r: i32| away(*at) <= r;
        let there = |at: At| away(at) > 3 || matches!(world(at), Place::Ready(_));
        self.finished.retain(|at, _| near(at, 4) && !around(*at).all(there));
        let finished = &self.finished;
        self.grounds.retain(|at, s| match s {
            Stage::Here(_) => near(at, 6) && !(-2..=2).all(|z| (-2..=2).all(|x| {
                let n = (at.0 + x, at.1 + z);
                finished.contains_key(&n) || there(n)
            })),
            _ => true,
        });
        let grounds = &self.grounds;
        self.furnished.retain(|at| grounds.contains_key(at));
    }
}

fn work(queue: &Queue, send: &Sender<(Done, f32)>, mut maker: Maker, optics: &[(u8, u8)]) {
    let mut finisher = Finisher::default();
    loop {
        let job = {
            let mut jobs = queue.jobs.lock().unwrap();
            loop {
                match jobs.pop_front() {
                    Some(j) => break j,
                    None => jobs = queue.wake.wait(jobs).unwrap(),
                }
            }
        };
        let begin = Instant::now();
        let done = match job {
            Job::Ground(at) => match maker.ground(at.0, at.1) {
                Ok(g) => Done::Ground(at, Box::new(g)),
                Err(e) => Done::Failed(format!("ground at {at:?}: {e}")),
            },
            Job::Furnish(at, nine, last) => {
                let nine = Box::new(maker.furnish(*nine));
                let columns = nine.iter().zip(last).filter(|n| n.1).map(|n| maker.column(n.0)).collect();
                Done::Furnish(at, nine, columns)
            }
            Job::Again(at, g) => {
                let c = maker.column(&g);
                Done::Again(at, g, c)
            }
            Job::Seek(q) => {
                let a = maker.seek(&q.what, q.from, q.radius, &q.known, q.scale);
                Done::Found(q, a)
            }
            Job::Light(nine) => Done::Light(finisher.finish(std::array::from_fn(|i| &*nine[i]), optics)),
        };
        if send.send((done, begin.elapsed().as_secs_f32())).is_err() {
            return;
        }
    }
}
