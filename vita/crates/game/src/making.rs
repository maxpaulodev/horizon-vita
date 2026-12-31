//! Land that nobody has seen yet, made while the game runs. A column goes through four stages, each of which needs the
//! one before in the columns around it: bare ground; its trees, ores and buildings, which reach into the neighbours and
//! are kept apart from the ground; finished blocks, once all neighbours have theirs; and light. None of these depends on
//! the order they are made in, so that whatever is let go comes out the same when it is made again. Threads of their own do it, behind the ones that
//! read and mesh, so that digging never waits for it.
use crate::stream::{At, Map, Set};
use horizon_vita_core::blocks::Blocks;
use horizon_vita_core::far::{Cell, Key, Looks};
use horizon_vita_core::finish::Finisher;
use horizon_vita_core::format::Column;
use horizon_vita_core::mesh::Models;
use horizon_vita_core::rules::Rules;
use horizon_vita_core::sim::{Answer, Quest};
use horizon_vita_land::{Ground, Land, Maker, Source, Works, tables};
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
    /// What blocks look like from afar.
    pub sight: Option<Sight>,
}
pub type Sight = (Arc<Models>, Arc<Looks>);

enum Job {
    Ground(At),
    /// What the middle one of nine gets, and what it does to the others.
    Work(At, [Arc<Ground>; 9]),
    /// The blocks of a column from its ground and the works of nine.
    Finish(Arc<Ground>, [Arc<Works>; 9]),
    Light([Arc<Column>; 9]),
    /// Where the nearest of some structure stands.
    Seek(Quest),
    /// Where one starts.
    Start,
    /// A tile of land as it is seen from afar.
    Far(Key),
}
enum Done {
    Open,
    Failed(String),
    Ground(At, Box<Ground>),
    Work(At, Box<Works>),
    Finish(Box<Column>),
    Light(Column),
    Found(Quest, Answer),
    Start([i32; 2]),
    Far(Key, Vec<Cell>),
}
#[derive(Default)]
struct Queue {
    jobs: Mutex<Jobs>,
    wake: Condvar,
}
#[derive(Default)]
struct Jobs {
    real: VecDeque<Job>,
    far: VecDeque<Key>,
    /// How many real ones were taken since the last far one.
    turn: usize,
}
impl Jobs {
    /// Far land comes after what one can walk on, but not only when there is nothing else to do.
    fn next(&mut self) -> Option<Job> {
        if !self.far.is_empty() && (self.real.is_empty() || self.turn >= FAR_EVERY) {
            self.turn = 0;
            return self.far.pop_front().map(Job::Far);
        }
        self.turn += 1;
        self.real.pop_front()
    }
}

/// What is being made, or is there.
enum Stage<T> {
    Asked,
    Here(Arc<T>),
}
impl<T> Stage<T> {
    fn here(&self) -> Option<&Arc<T>> {
        if let Stage::Here(t) = self { Some(t) } else { None }
    }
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
    grounds: Map<Stage<Ground>>,
    works: Map<Stage<Works>>,
    /// All blocks there, no light yet.
    finished: Map<Stage<Column>>,
    lighting: Set,
    under_way: usize,
    center: At,
    /// Whether there may be something to do that there was not before.
    stirred: bool,
    /// Columns made since it was last looked through for what is done with.
    untidy: usize,
    /// Columns made, and the seconds each stage took.
    pub count: usize,
    spent: [f32; 3],
    /// The same since the start, for the benchmark: grounds made, and the seconds for ground, furnishing and light.
    pub grounds_made: usize,
    pub seconds: [f32; 3],
    /// Answers nobody has taken yet.
    pub found: Vec<(Quest, Answer)>,
    /// Tiles of far land nobody has taken yet, how many were made, and the seconds that took.
    pub far: Vec<(Key, Vec<Cell>)>,
    pub far_made: (usize, f32),
    far_way: usize,
}

/// One on each core a game may use: the third fills what the game itself leaves of the first.
const THREADS: usize = 3;
/// One for each thread to work on and one to go on with.
const IN_FLIGHT: usize = 2 * THREADS;
/// Every so many steps towards real land there is one tile of far land, if any is asked for: that is sixteen columns for
/// less time than a single real one takes, and there is something to be seen where these are late.
const FAR_EVERY: usize = 4;
/// Columns that are worked towards at once.
const AHEAD: usize = 12;
/// After so many columns it is time to let go of what they were made from.
const TIDY: usize = 24;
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
                let (q, send, land, optics, sight) = (q.clone(), send.clone(), land.clone(), optics.clone(), recipe.sight.clone());
                let more = std::thread::Builder::new().name(format!("land {i}")).stack_size(STACK).spawn(move || {
                    crate::platform::pin_maker(i);
                    work(&q, &send, land.maker(), &optics, &sight)
                });
                if let Err(e) = more {
                    crate::platform::log(&format!("land: thread {i}: {e}"));
                }
            }
            let _ = send.send((Done::Open, 0.0));
            work(&q, &send, land.maker(), &optics, &recipe.sight)
        })?;
        Ok(Self {
            queue,
            done,
            open: false,
            grounds: Map::default(),
            works: Map::default(),
            finished: Map::default(),
            lighting: Set::default(),
            under_way: 0,
            center: (0, 0),
            stirred: true,
            untidy: 0,
            count: 0,
            spent: [0.0; 3],
            grounds_made: 0,
            seconds: [0.0; 3],
            found: Vec::new(),
            far: Vec::new(),
            far_made: (0, 0.0),
            far_way: 0,
        })
    }

    /// Something has changed in what the world has.
    pub fn stir(&mut self) {
        self.stirred = true;
    }

    #[cfg(not(target_os = "vita"))]
    pub fn stat(&self) -> String {
        let here: Vec<[usize; 6]> = self.grounds.values().filter_map(|g| Some(g.here()?.bytes())).collect();
        let works: usize = self.works.values().filter_map(|w| Some(w.here()?.bytes())).sum();
        let sum: Vec<usize> = (0..6).map(|i| here.iter().map(|b| b[i]).sum::<usize>() / here.len().max(1)).collect();
        format!("{} grounds of {sum:?} bytes, {} works of {} KB in all, {} finished, {} under way", self.grounds.len(), self.works.len(), works / 1024, self.finished.len(), self.under_way)
    }
    /// Whether another tile of far land may be asked for.
    pub fn far_room(&self) -> bool {
        self.open && self.far_way < if self.under_way == 0 { THREADS + 1 } else { 1 }
    }
    pub fn ask_far(&mut self, key: Key) {
        self.far_way += 1;
        self.queue.jobs.lock().unwrap().far.push_back(key);
        self.queue.wake.notify_one();
    }
    /// Has one of the makers look for a structure; `false` while they are not ready.
    pub fn seek(&mut self, q: Quest) -> Option<Quest> {
        if !self.open {
            return Some(q);
        }
        self.queue.jobs.lock().unwrap().real.push_front(Job::Seek(q));
        self.queue.wake.notify_one();
        None
    }
    /// The column a new world starts at, once it is known; before that nothing else is made.
    pub fn begin(&mut self) -> Result<Option<[i32; 2]>, String> {
        while let Ok((done, _)) = self.done.try_recv() {
            match done {
                Done::Open => {
                    self.open = true;
                    self.queue.jobs.lock().unwrap().real.push_front(Job::Start);
                    self.queue.wake.notify_one();
                }
                Done::Start(at) => return Ok(Some(at)),
                Done::Failed(e) => return Err(e),
                _ => {}
            }
        }
        Ok(None)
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
                Done::Work(..) | Done::Finish(..) => self.seconds[1] += seconds,
                Done::Light(_) => self.seconds[2] += seconds,
                _ => {}
            }
            match done {
                Done::Open => {
                    self.open = true;
                    continue;
                }
                Done::Failed(e) => return Err(e),
                Done::Start(_) => continue,
                Done::Far(key, cells) => {
                    self.far_way -= 1;
                    self.far_made = (self.far_made.0 + 1, self.far_made.1 + seconds);
                    if self.far_made.0.is_multiple_of(25) {
                        crate::platform::log(&format!("far land: {} tiles, {:.0} ms each", self.far_made.0, self.far_made.1 * 1000.0 / self.far_made.0 as f32));
                    }
                    self.far.push((key, cells));
                    continue;
                }
                // It was not among the work that is counted.
                Done::Found(q, a) => {
                    self.found.push((q, a));
                    continue;
                }
                Done::Ground(at, g) => {
                    self.grounds.insert(at, Stage::Here(g.into()));
                    self.spent[0] += seconds;
                }
                Done::Work(at, w) => {
                    self.works.insert(at, Stage::Here(w.into()));
                    self.spent[1] += seconds;
                }
                Done::Finish(c) => {
                    self.finished.insert((c.x, c.z), Stage::Here(c.into()));
                    self.spent[1] += seconds;
                }
                Done::Light(c) => {
                    self.lighting.remove(&(c.x, c.z));
                    // The world has it now.
                    self.finished.remove(&(c.x, c.z));
                    made.push(c);
                    self.count += 1;
                    self.untidy += 1;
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
            self.untidy = TIDY;
        }
        // Now and then, and once more when all is made.
        if self.untidy >= TIDY || self.untidy > 0 && self.under_way == 0 {
            self.untidy = 0;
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
            self.queue.jobs.lock().unwrap().real.extend(jobs);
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
                    Some(c) => nine.extend(c.here().cloned()),
                    None => self.finish(n, jobs),
                },
            }
        }
        if let Ok(nine) = nine.try_into() {
            self.lighting.insert(at);
            jobs.push(Job::Light(nine));
        }
    }
    fn finish(&mut self, at: At, jobs: &mut Vec<Job>) {
        let works: Vec<_> = around(at).filter_map(|n| self.works.get(&n)?.here().cloned()).collect();
        // Its own ground is there if the works of all around it are, or has been let go since.
        let ground = self.ground(at, jobs);
        match (<[_; 9]>::try_from(works), ground) {
            (Ok(works), Some(ground)) => {
                self.finished.insert(at, Stage::Asked);
                jobs.push(Job::Finish(ground, works));
            }
            (Ok(_), None) => {}
            (Err(_), _) => around(at).for_each(|n| self.work(n, jobs)),
        }
    }
    fn ground(&mut self, at: At, jobs: &mut Vec<Job>) -> Option<Arc<Ground>> {
        match self.grounds.get(&at) {
            Some(g) => g.here().cloned(),
            None => {
                self.grounds.insert(at, Stage::Asked);
                jobs.push(Job::Ground(at));
                None
            }
        }
    }
    fn work(&mut self, at: At, jobs: &mut Vec<Job>) {
        if self.works.contains_key(&at) {
            return;
        }
        let nine: Vec<_> = around(at).filter_map(|n| self.ground(n, jobs)).collect();
        if let Ok(nine) = nine.try_into() {
            self.works.insert(at, Stage::Asked);
            jobs.push(Job::Work(at, nine));
        }
    }

    /// Lets go of what is far away, or done with.
    fn tidy(&mut self, beyond: impl Fn(At) -> i32, world: &impl Fn(At) -> Place) {
        let center = self.center;
        let away = |at: At| beyond((at.0 - center.0, at.1 - center.1));
        let near = |at: &At, r: i32| away(*at) <= r;
        let there = |at: At| away(at) > 3 || matches!(world(at), Place::Ready(_));
        // What is being made stays until it is there.
        self.finished.retain(|at, c| c.here().is_none() || near(at, 4) && !around(*at).all(there));
        let finished = &self.finished;
        let done = |at: At| finished.contains_key(&at) || there(at);
        self.works.retain(|at, w| w.here().is_none() || near(at, 5) && !around(*at).all(done));
        let works = &self.works;
        self.grounds.retain(|at, g| {
            g.here().is_none() || near(at, 6) && !(done(*at) && around(*at).all(|n| works.contains_key(&n) || around(n).all(done)))
        });
    }
}

fn work(queue: &Queue, send: &Sender<(Done, f32)>, mut maker: Maker, optics: &[(u8, u8)], sight: &Option<Sight>) {
    let mut finisher = Finisher::default();
    loop {
        let job = {
            let mut jobs = queue.jobs.lock().unwrap();
            loop {
                match jobs.next() {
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
            Job::Work(at, nine) => Done::Work(at, Box::new(maker.work(std::array::from_fn(|i| &*nine[i])))),
            Job::Finish(ground, works) => {
                let whole = maker.finish(&ground, std::array::from_fn(|i| &*works[i]));
                Done::Finish(Box::new(maker.column(&whole)))
            }
            Job::Start => maker.start().map_or_else(|e| Done::Failed(format!("where to start: {e}")), Done::Start),
            Job::Far(key) => match sight.as_ref().map(|s| maker.far(key, &s.0, &s.1)) {
                Some(Ok(cells)) => Done::Far(key, cells),
                // Then there is nothing to be seen there.
                _ => Done::Far(key, Vec::new()),
            },
            Job::Seek(q) => {
                let a = maker.seek(&q.what, q.from, q.radius, &q.known, q.scale);
                Done::Found(q, a)
            }
            Job::Light(nine) => Done::Light(finisher.finish(std::array::from_fn(|i| &*nine[i]), optics)),
        };
        crate::stream::drag_by("SLOW_LAND", begin);
        if send.send((done, begin.elapsed().as_secs_f32())).is_err() {
            return;
        }
    }
}
