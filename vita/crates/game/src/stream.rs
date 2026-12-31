//! The world in memory: loads and meshes columns on two worker threads, nearest first, takes changes to blocks, and
//! writes changed columns to the memory card. Where the world file ends, new land is made (`making`).
use crate::far;
use horizon_vita_core::far::{Cell, Key, Looks};
use crate::making::{Making, Place, Recipe};
use crate::app::MAX_RADIUS;
use horizon_vita_core::sim::{Answer, Quest};
use crate::store::{Kind, Store, Tables};
use horizon_vita_core::blocks::{Blocks, Land, World};
use horizon_vita_core::edit::{Area, Dim};
use horizon_vita_core::format::{self, Column, Header, S, index};
use horizon_vita_core::mesh::{Mesh, Mesher, Models, origin};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::hash::{BuildHasherDefault, Hasher};
use std::io::BufReader;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

pub type At = (i32, i32);
type Around = [Option<Arc<Column>>; 9];

/// Every block that is looked up goes through a column's place: the standard hash takes too long for that.
#[derive(Default)]
pub struct Quick(u32);
impl Hasher for Quick {
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|&b| self.write_i32(b as i32));
    }
    fn write_i32(&mut self, v: i32) {
        self.0 = (self.0.rotate_left(5) ^ v as u32).wrapping_mul(0x9e37_79b9);
    }
    fn finish(&self) -> u64 {
        // The table takes its place from the low bits and its tag from the top seven.
        let h = self.0 ^ self.0 >> 15;
        (h as u64) << 32 | h as u64
    }
}
pub type Map<V> = HashMap<At, V, BuildHasherDefault<Quick>>;
pub type Set = HashSet<At, BuildHasherDefault<Quick>>;

enum Job {
    Load(At),
    /// A column, and whether with all its faces or only those for the view from afar.
    Mesh(At, Box<Around>, bool),
    /// Some sections of a column, a bit each, and whether the dark ones too get faces: somebody is there to see them.
    Patch(At, u64, Box<Around>, bool, bool),
    /// A column again, with all its faces.
    Regrade(At, Box<Around>),
    /// A column that is let go of but not written yet.
    Put(At, Arc<Column>, Kind),
    /// A tile of land as it is seen from afar, and some that are to be there next time.
    LoadFar(Key),
    MeshFar(Box<far::Work>),
    PutFar(Vec<(Key, u64, Arc<Vec<Cell>>)>),
    /// Writes all that waits, with the player's side of the game.
    Save(String),
}
enum Done {
    Load(At, std::io::Result<Option<Column>>),
    Put(At),
    /// With the liquids in it that have somewhere to run.
    Mesh(At, Vec<Mesh>, Vec<[i32; 3]>),
    /// With the seconds it took.
    Patch(At, Vec<(usize, Mesh)>, f32),
    Regrade(At, Vec<Mesh>),
    Save(std::io::Result<()>),
    /// A tile of far land from the card, if it is there.
    Far(Key, Afar),
    /// The land could not be written.
    Full(std::io::Error),
}
/// What waits for a worker. Few enough at a time that what comes first is decided late, by what is then near.
#[derive(Default)]
struct Jobs {
    /// Changes of shape near the player, which go before all else, even in the middle of a column.
    near: VecDeque<Job>,
    rest: VecDeque<Job>,
    /// Tiles of far land to be meshed: little work, and what is near waits for it to be drawn itself.
    far: VecDeque<far::Work>,
    /// What has to do with the card, for the thread that does nothing else.
    card: VecDeque<Job>,
}
struct Shared {
    jobs: Mutex<Jobs>,
    wake: Condvar,
    card: Condvar,
    header: Arc<Header>,
    models: Arc<Models>,
    /// What it all looks like from afar, if there is far land.
    looks: Option<Arc<Looks>>,
    blocks: Arc<Blocks>,
    store: Option<Store>,
    /// Columns read and packed and writes to the card, and the microseconds each of these took in all.
    card_times: [AtomicU32; 6],
}

enum Slot {
    Loading,
    /// Outside the world, or damaged.
    Missing,
    /// Nowhere yet: it is being made.
    New,
    Ready(Arc<Column>),
}

/// The columns by where they are. Every block anyone looks at is found through this, so a column lies where its place
/// says; only what is so far off that it would share another's cell goes to a table beside.
struct Grid {
    cells: Vec<Option<(At, Slot)>>,
    rest: Map<Slot>,
}
const SIDE: i32 = 32;
impl Default for Grid {
    fn default() -> Self {
        Self { cells: (0..SIDE * SIDE).map(|_| None).collect(), rest: Map::default() }
    }
}
impl Grid {
    #[inline]
    fn cell(at: &At) -> usize {
        ((at.1 & (SIDE - 1)) * SIDE + (at.0 & (SIDE - 1))) as usize
    }
    #[inline]
    fn get(&self, at: &At) -> Option<&Slot> {
        match &self.cells[Self::cell(at)] {
            Some((p, s)) if p == at => Some(s),
            _ if self.rest.is_empty() => None,
            _ => self.rest.get(at),
        }
    }
    fn get_mut(&mut self, at: &At) -> Option<&mut Slot> {
        match &mut self.cells[Self::cell(at)] {
            Some((p, s)) if p == at => Some(s),
            _ => self.rest.get_mut(at),
        }
    }
    fn insert(&mut self, at: At, slot: Slot) {
        if let Some(s) = self.get_mut(&at) {
            *s = slot;
        } else {
            match &mut self.cells[Self::cell(&at)] {
                c @ None => *c = Some((at, slot)),
                _ => _ = self.rest.insert(at, slot),
            }
        }
    }
    fn values(&self) -> impl Iterator<Item = &Slot> {
        self.cells.iter().flatten().map(|c| &c.1).chain(self.rest.values())
    }
    fn values_mut(&mut self) -> impl Iterator<Item = &mut Slot> {
        self.cells.iter_mut().flatten().map(|c| &mut c.1).chain(self.rest.values_mut())
    }
    fn retain(&mut self, keep: impl Fn(&At, &Slot) -> bool) {
        for c in &mut self.cells {
            if c.as_ref().is_some_and(|(at, s)| !keep(at, s)) {
                *c = None;
            }
        }
        self.rest.retain(|at, s| keep(at, s));
    }
}

/// What became of a tile of far land that was asked for.
pub enum Afar {
    /// As it was put on the card, with the columns that were taken from real ones.
    Kept(u64, Arc<Vec<Cell>>),
    /// It has to be made.
    Absent,
    Made(Vec<Cell>),
    Meshed(far::Worked),
}
/// What an update brings for the renderer.
#[derive(Default)]
pub struct News {
    pub fresh: Vec<(At, Vec<Mesh>)>,
    pub patched: Vec<(At, Vec<(usize, Mesh)>)>,
    pub regraded: Vec<(At, Vec<Mesh>)>,
    /// Columns one has gone away from, which need only the faces for the view from afar.
    pub coarser: Vec<At>,
    pub gone: Vec<At>,
    /// How long changes took from the world to the screen, in seconds, a column's oldest each.
    pub waited: Vec<f32>,
    /// The same for what was to be timed.
    pub echo: Option<f32>,
    /// Liquids of new columns that have somewhere to run.
    pub runs: Vec<[i32; 3]>,
}

pub struct Stream {
    shared: Arc<Shared>,
    blocks: Arc<Blocks>,
    done: Receiver<Done>,
    columns: Grid,
    /// Columns whose mesh was asked for, and whether it came.
    meshed: Map<bool>,
    /// Those of them that have only the faces for the view from afar.
    coarse: Set,
    /// Sections to mesh again, and the columns that is under way for.
    stale: Map<u64>,
    /// Where light has to be mended, and whether nobody waits to see it.
    dim: Vec<(Dim, bool)>,
    /// Those that changed shape near the player.
    near: Map<u64>,
    patching: Set,
    /// Where the player is.
    pub me: [i32; 3],
    /// Since when the oldest change of a column has waited to be meshed, and of those that are being meshed.
    since: Map<Instant>,
    away: Map<Instant>,
    /// Those of them where somebody did something: nobody has to wait to see that.
    soon: Set,
    /// Whether what changes now does so by itself.
    nature: bool,
    /// What is being timed: since when, and the columns still to be seen, with whether their mesh is under way.
    timed: Option<(Instant, Map<bool>)>,
    /// Sections meshed because of changes, and the seconds that took.
    pub meshing: (usize, f32),
    /// While nothing is to last: the columns that were changed, as they were.
    held: Option<Map<Arc<Column>>>,
    /// Sections that were held back and are now looked for.
    asked: Map<u64>,
    /// Columns the card does not have like this, and those that are being packed.
    unsaved: Map<Kind>,
    saving: Set,
    /// The player's side of the game to write next with all that waits, and whether that is under way.
    game: Option<String>,
    writing: bool,
    /// Meshes under way.
    waiting: usize,
    /// Columns being read.
    reading: usize,
    making: Option<Making>,
    /// Whether memory is so short that no land is kept beyond the view.
    pub tight: bool,
    /// Whether columns far off have only the faces for the view from afar; and those to be meshed again since that was
    /// changed.
    joined: bool,
    again: Set,
    /// Whether new land is written to the card.
    pub keep: bool,
    /// Where the player was, and which way they have been going lately.
    was: [i32; 3],
    drift: [f32; 2],
    /// Offsets in the order they are wanted, for a radius, how far beyond it, and a heading.
    order: ((i32, i32, At), Vec<At>),
    pub errors: usize,
    /// Why the last write failed.
    pub trouble: Option<String>,
    far: Vec<(Key, Afar)>,
}

/// Jobs handed out at once: enough to keep both threads busy, few enough that turning round is noticed.
const IN_FLIGHT: usize = 6;
const THREADS: usize = 2;
/// Of these, columns with changes. More changes to one that waits come along with it, so few at a time are also less
/// work in all.
const PATCHES: usize = 3;
/// How near a change has to be to go before everything else, in blocks.
const HOT: i32 = 12;
/// What a chunk's distance counts for against time spent waiting, in seconds.
const PATIENCE: f32 = 0.1;
/// Columns that are read at once, and those that are packed.
const READS: usize = 6;
const PACKS: usize = 4;
/// Seconds that what grew or ran by itself waits to be meshed again, for each column it is away: water takes a step
/// four times a second, and leaves fall one by one.
const REST: f32 = 1.5;
/// How far ahead of who walks the middle of what is wanted lies, in columns.
const AHEAD: f32 = 2.0;
/// Columns this near get all their faces, those this far away keep only the ones for the view from afar: that saves
/// more than half of the memory the GPU needs.
const FINE: i32 = 4;
const COARSE: i32 = 6;
/// Rings of land beyond the view that are made while there is time, for when one walks there.
const SPARE: i32 = 2;

/// How many columns a place lies outside the view of `r` columns, which is as round as the original's.
pub fn outside(o: At, r: i32) -> i32 {
    // Thousands of places are asked for whenever one steps over a border: the answers lie ready.
    const SIDE: usize = 32;
    static KNOWN: std::sync::OnceLock<Vec<[u8; SIDE * SIDE]>> = std::sync::OnceLock::new();
    let (x, z) = (o.0.unsigned_abs() as usize, o.1.unsigned_abs() as usize);
    if x < SIDE && z < SIDE && (0..=MAX_RADIUS).contains(&r) {
        let all = KNOWN.get_or_init(|| (0..=MAX_RADIUS).map(|r| std::array::from_fn(|i| reckoned(((i % SIDE) as i32, (i / SIDE) as i32), r) as u8)).collect());
        return all[r as usize][z * SIDE + x] as i32;
    }
    reckoned(o, r)
}
fn reckoned(o: At, r: i32) -> i32 {
    // No view is as narrow as nothing.
    let r = r.max(1);
    let (x, z) = (o.0.abs(), o.1.abs());
    let within = |k: i32| {
        let (a, b) = ((x - k - 1).max(0), (z - k - 1).max(0));
        a * a + b * b < r * r
    };
    // It takes at least so many to come within the view at all.
    (((x.max(z) - r - 1).max(0))..).find(|&k| within(k)).unwrap_or(0)
}

impl Stream {
    pub fn new(path: &str, header: Arc<Header>, models: Arc<Models>, blocks: Arc<Blocks>, store: Option<Store>, land: Option<Recipe>) -> std::io::Result<Self> {
        let shared = Arc::new(Shared { jobs: Mutex::default(), wake: Condvar::new(), card: Condvar::new(), header, models, looks: land.as_ref().and_then(|l| Some(l.sight.as_ref()?.1.clone())), blocks: blocks.clone(), store, card_times: Default::default() });
        let (send, done) = channel();
        for i in 0..THREADS {
            let (shared, send) = (shared.clone(), send.clone());
            std::thread::Builder::new().name(format!("stream {i}")).stack_size(256 << 10).spawn(move || {
                crate::platform::pin_worker(i);
                work(&shared, &send)
            })?;
        }
        let (s, file) = (shared.clone(), File::open(path)?);
        std::thread::Builder::new().name("card".into()).stack_size(256 << 10).spawn(move || {
            crate::platform::pin_card();
            tend_card(&s, &send, file)
        })?;
        let making = land.and_then(|r| Making::start(r).map_err(|e| crate::platform::log(&format!("no new land: {e}"))).ok());
        Ok(Self {
            shared,
            blocks,
            making,
            tight: false,
            joined: true,
            again: Set::default(),
            keep: true,
            done,
            columns: Grid::default(),
            meshed: Map::default(),
            coarse: Set::default(),
            stale: Map::default(),
            dim: Vec::new(),
            near: Map::default(),
            me: [0; 3],
            patching: Set::default(),
            since: Map::default(),
            away: Map::default(),
            soon: Set::default(),
            nature: false,
            timed: None,
            meshing: (0, 0.0),
            held: None,
            asked: Map::default(),
            unsaved: Map::default(),
            saving: Set::default(),
            game: None,
            writing: false,
            waiting: 0,
            reading: 0,
            was: [0; 3],
            drift: [0.0; 2],
            order: ((-1, 0, (0, 0)), Vec::new()),
            errors: 0,
            trouble: None,
            far: Vec::new(),
        })
    }

    pub fn column(&self, x: i32, z: i32) -> Option<&Arc<Column>> {
        match self.columns.get(&(x, z)) {
            Some(Slot::Ready(c)) => Some(c),
            _ => None,
        }
    }
    pub fn loaded(&self) -> usize {
        self.columns.values().filter(|s| matches!(s, Slot::Ready(_))).count()
    }
    /// Whether everything within `radius` is meshed.
    pub fn settled(&self, center: At, radius: i32) -> bool {
        self.waiting == 0 && self.reading == 0 && self.saving.is_empty() && self.stale.is_empty() && self.near.is_empty() && self.asked.is_empty() && self.view(center, radius).all(|at| self.settled_at(at))
    }
    /// The columns one sees from a place.
    fn view(&self, center: At, radius: i32) -> impl Iterator<Item = At> {
        (-radius..=radius).flat_map(move |z| (-radius..=radius).map(move |x| (x, z))).filter(move |o| outside(*o, radius) == 0).map(move |o| (center.0 + o.0, center.1 + o.1))
    }
    fn settled_at(&self, at: At) -> bool {
        matches!(self.columns.get(&at), Some(Slot::Missing)) || self.meshed.get(&at) == Some(&true)
    }
    /// Has the card looked at for a tile of far land.
    pub fn load_far(&mut self, key: Key) {
        self.shared.jobs.lock().unwrap().card.push_back(Job::LoadFar(key));
        self.shared.card.notify_one();
    }
    pub fn keep_far(&mut self, tiles: Vec<(Key, u64, Arc<Vec<Cell>>)>) {
        self.shared.jobs.lock().unwrap().card.push_back(Job::PutFar(tiles));
        self.shared.card.notify_one();
    }
    /// Has a tile meshed.
    pub fn mesh_far(&mut self, w: far::Work) {
        self.shared.jobs.lock().unwrap().far.push_back(w);
        self.shared.wake.notify_one();
    }
    /// Whether somebody has the time to make one.
    pub fn far_room(&self) -> bool {
        self.making.as_ref().is_some_and(Making::far_room)
    }
    /// Has a tile of far land made, if so.
    pub fn make_far(&mut self, key: Key) -> bool {
        let Some(m) = self.making.as_mut().filter(|m| m.far_room()) else { return false };
        m.ask_far(key);
        true
    }
    /// What came of all that since the last time.
    pub fn take_far(&mut self) -> Vec<(Key, Afar)> {
        let made = self.making.iter_mut().flat_map(|m| m.far.drain(..)).map(|(key, cells)| (key, Afar::Made(cells)));
        self.far.drain(..).chain(made).collect()
    }
    /// The column a new world starts at, once it is known.
    pub fn begin(&mut self) -> Result<Option<[i32; 2]>, String> {
        self.making.as_mut().ok_or("the folder land is needed for that")?.begin()
    }
    /// Tiles of far land made, and the seconds that took.
    #[cfg(not(target_os = "vita"))]
    pub fn far_made(&self) -> (usize, f32) {
        self.making.as_ref().map_or((0, 0.0), |m| m.far_made)
    }
    pub fn joined(&self) -> bool {
        self.joined
    }
    /// Has faces that look alike be one from afar, or not.
    pub fn join(&mut self, on: bool) {
        if std::mem::replace(&mut self.joined, on) != on {
            self.again = self.meshed.keys().copied().collect();
        }
    }
    /// Whether a save is under way.
    pub fn saving(&self) -> bool {
        self.game.is_some() || self.writing
    }
    #[cfg(test)]
    pub fn saved(&self) -> bool {
        self.unsaved.is_empty() && self.saving.is_empty() && !self.saving()
    }

    fn around(&self, at: At) -> Option<Box<Around>> {
        let mut around: Around = Default::default();
        for (i, a) in around.iter_mut().enumerate() {
            match self.columns.get(&(at.0 + i as i32 % 3 - 1, at.1 + i as i32 / 3 - 1)) {
                Some(Slot::Ready(c)) => *a = Some(c.clone()),
                Some(Slot::Missing) => {}
                _ => return None,
            }
        }
        around[4].is_some().then(|| Box::new(around))
    }

    /// How many columns were read and packed and how often the card was written to, and the seconds that took.
    pub fn card_times(&self) -> [(u32, f32); 3] {
        let v = |i: usize| self.shared.card_times[i].load(Relaxed);
        [0, 2, 4].map(|i| (v(i), v(i + 1) as f32 / 1e6))
    }
    /// Whether there is land beyond what the file holds, and how many columns of it were made since the start.
    pub fn makes(&self) -> bool {
        self.making.is_some()
    }
    /// With them the grounds made, and the seconds that took on all threads together: ground, furnishing and light.
    pub fn made(&self) -> (usize, usize, [f32; 3]) {
        self.making.as_ref().map_or_else(Default::default, |m| (m.count, m.grounds_made, m.seconds))
    }
    /// Rings of land made beyond the view.
    fn spare(&self) -> i32 {
        if self.tight { 0 } else { SPARE }
    }
    /// How far around the view columns are kept.
    fn margin(&self) -> i32 {
        if self.making.is_some() { 2 + self.spare() } else { 2 }
    }
    /// Writes all that changed and the player's side of the game.
    pub fn save(&mut self, text: String) {
        if self.shared.store.is_some() {
            self.game = Some(text);
        }
    }
    pub fn saved_games(&self) -> Vec<String> {
        self.shared.store.as_ref().map(Store::load_game).unwrap_or_default()
    }
    /// Has sections meshed that were held back so far, a bit each.
    pub fn fetch(&mut self, at: At, sections: u64) {
        *self.asked.entry(at).or_insert(0) |= sections;
    }
    pub fn timing(&self) -> bool {
        self.timed.is_some()
    }
    /// What holds a column's changes back, for the log.
    #[cfg(not(target_os = "vita"))]
    pub fn why(&self, x: i32, z: i32) -> String {
        let at = (x >> 4, z >> 4);
        format!("meshed {:?} patching {} stale {} asked {} coarse {}; in all: waiting {} stale {} asked {} patching {} unsaved {} saving {}", self.meshed.get(&at), self.patching.contains(&at), self.stale.contains_key(&at), self.asked.contains_key(&at), self.coarse.contains(&at), self.waiting, self.stale.len(), self.asked.len(), self.patching.len(), self.unsaved.len(), self.saving.len())
    }
    /// Times what began at `from` until all that changed in these columns so far is on the screen.
    pub fn time(&mut self, from: Instant, columns: impl IntoIterator<Item = At>) {
        let waits = |at: &At| self.stale.contains_key(at) || self.near.contains_key(at);
        self.timed = Some((from, columns.into_iter().filter(|at| waits(at) || self.patching.contains(at)).map(|at| (at, !waits(&at))).collect()));
    }
    /// From here on nothing that changes is written, until `undo` takes it back.
    pub fn hold(&mut self) {
        self.held.get_or_insert_default();
    }
    pub fn undo(&mut self) {
        for (at, old) in self.held.take().into_iter().flatten() {
            let Some(Slot::Ready(now)) = self.columns.get_mut(&at) else { continue };
            let same = |a: &Option<format::Section>, b: &Option<format::Section>| match (a, b) {
                (Some(a), Some(b)) => a.blocks.same(&b.blocks) && a.light.same(&b.light),
                (a, b) => a.is_none() && b.is_none(),
            };
            let mask = now.sections.iter().zip(&old.sections).enumerate().filter(|(_, (a, b))| !same(a, b)).fold(0u64, |m, (i, _)| m | 1 << i);
            *now = old;
            let mask = (mask | mask << 1 | mask >> 1) & ((1 << self.shared.header.sections) - 1);
            for i in 0..9 {
                let at = (at.0 + i % 3 - 1, at.1 + i / 3 - 1);
                *self.stale.entry(at).or_insert(0) |= mask;
                self.since.entry(at).or_insert_with(Instant::now);
            }
        }
    }
    /// How many columns in range are not to be seen yet, and how far off the nearest is.
    pub fn lacks(&self, center: At, radius: i32) -> (usize, i32) {
        let missing = self.view(center, radius).filter(|at| self.meshed.get(at) != Some(&true));
        missing.fold((0, radius + 1), |(n, near), at| (n + 1, near.min((at.0 - center.0).abs().max((at.1 - center.1).abs()))))
    }
    /// What it holds, for a look from outside.
    #[cfg(not(target_os = "vita"))]
    pub fn stat(&self) -> String {
        let (mut blocks, mut light) = (HashSet::new(), HashSet::new());
        let mut n = 0;
        for c in self.columns.values().filter_map(|s| if let Slot::Ready(c) = s { Some(c) } else { None }) {
            n += 1;
            for s in c.sections.iter().flatten() {
                blocks.insert(s.blocks.as_ptr());
                light.insert(s.light.as_ptr());
            }
        }
        let mb = (blocks.len() * 8192 + light.len() * 4096) as f32 / 1e6;
        format!("{n} columns of {mb:.0} MB, {} blocks and {} lights, {} unsaved, {} stale, {} asked; {}", blocks.len(), light.len(), self.unsaved.len(), self.stale.len(), self.asked.len(), self.making.as_ref().map(|m| m.stat()).unwrap_or_default())
    }
    /// Takes finished work and hands out more.
    pub fn update(&mut self, center: At, radius: i32) -> News {
        // What was set outside of a tick.
        self.lighten();
        let mut news = News::default();
        while let Ok(done) = self.done.try_recv() {
            if matches!(done, Done::Mesh(..) | Done::Patch(..) | Done::Regrade(..)) {
                self.waiting -= 1;
            }
            match done {
                Done::Load(at, result) => {
                    self.reading -= 1;
                    let none = if self.making.is_some() { Slot::New } else { Slot::Missing };
                    let slot = match result {
                        Ok(Some(c)) => Slot::Ready(Arc::new(c)),
                        Ok(None) => none,
                        Err(e) => {
                            crate::platform::log(&format!("column {at:?}: {e}"));
                            self.errors += 1;
                            none
                        }
                    };
                    if let Some(m) = &mut self.making {
                        m.stir();
                    }
                    self.columns.insert(at, slot);
                }
                Done::Mesh(at, meshes, mut runs) => {
                    if let Some(m) = self.meshed.get_mut(&at) {
                        *m = true;
                        news.runs.append(&mut runs);
                        news.fresh.push((at, meshes));
                    }
                }
                Done::Patch(at, sections, seconds) => {
                    self.patching.remove(&at);
                    self.meshing = (self.meshing.0 + sections.len(), self.meshing.1 + seconds);
                    if let Some((_, left)) = &mut self.timed {
                        left.retain(|t, under_way| *t != at || !*under_way);
                    }
                    news.waited.extend(self.away.remove(&at).map(|t| t.elapsed().as_secs_f32()));
                    if self.meshed.contains_key(&at) {
                        news.patched.push((at, sections));
                    }
                }
                Done::Regrade(at, meshes) => {
                    self.patching.remove(&at);
                    if self.meshed.contains_key(&at) {
                        news.regraded.push((at, meshes));
                    }
                }
                Done::Put(at) => _ = self.saving.remove(&at),
                Done::Far(key, tile) => self.far.push((key, tile)),
                Done::Save(result) => {
                    self.writing = false;
                    self.trouble = result.err().map(|e| e.to_string());
                    if let Some(e) = &self.trouble {
                        crate::platform::log(&format!("could not save: {e}"));
                    }
                }
                Done::Full(e) => {
                    crate::platform::log(&format!("could not write new land: {e}"));
                    self.trouble = Some(e.to_string());
                }
            }
        }
        let far = |at: &At| (at.0 - center.0).abs().max((at.1 - center.1).abs());
        let beyond = |at: &At| outside((at.0 - center.0, at.1 - center.1), radius);
        news.gone = self.meshed.keys().filter(|a| beyond(a) > 1).copied().collect();
        for at in &news.gone {
            self.meshed.remove(at);
            self.coarse.remove(at);
            self.again.remove(at);
        }
        if let Some((_, left)) = &mut self.timed {
            left.retain(|at, _| self.meshed.contains_key(at));
        }
        news.echo = self.timed.take_if(|t| t.1.is_empty()).map(|t| t.0.elapsed().as_secs_f32());
        self.make(center, radius);
        let (mut card, mut new) = (Vec::new(), Vec::new());
        // What is left behind is packed until it is written. Everything is when the player says so.
        let keep = self.margin();
        let all = !self.writing && self.game.is_some();
        let due: Vec<(At, Kind)> = self.unsaved.iter().filter(|(at, _)| all || beyond(at) > keep && !self.saving.contains(at)).map(|(at, k)| (*at, *k)).collect();
        for (at, kind) in due.into_iter().take(if all { usize::MAX } else { PACKS.saturating_sub(self.saving.len()) }) {
            if let Some(Slot::Ready(c)) = self.columns.get(&at) {
                card.push(Job::Put(at, c.clone(), kind));
                self.saving.insert(at);
            }
            self.unsaved.remove(&at);
        }
        if all && let Some(text) = self.game.take() {
            self.writing = true;
            card.push(Job::Save(text));
        }
        // A column still being read stays until it arrives, a changed one until it is packed.
        let (unsaved, saving) = (&self.unsaved, &self.saving);
        self.columns.retain(|at, s| beyond(at) <= keep || matches!(s, Slot::Loading) || unsaved.contains_key(at) || saving.contains(at));

        // Changes come before new land: those of shape near the player at once, the others by how near they are and
        // how long they have waited.
        self.stale.retain(|at, _| self.meshed.contains_key(at));
        self.near.retain(|at, _| self.meshed.contains_key(at));
        self.since.retain(|at, _| self.stale.contains_key(at) || self.near.contains_key(at));
        self.soon.retain(|at| self.since.contains_key(at));
        let ready = |s: &Self, at: &At| s.meshed.get(at) == Some(&true) && !s.patching.contains(at);
        let mut near = Vec::new();
        for at in self.near.keys().filter(|at| ready(self, at)).copied().collect::<Vec<_>>() {
            if let Some(around) = self.around(at) {
                let mask = self.near.remove(&at).unwrap_or(0);
                if let Some(rest) = self.stale.get_mut(&at) {
                    *rest &= !mask;
                    if *rest == 0 {
                        self.stale.remove(&at);
                    }
                }
                near.push(self.patch(at, mask, around, true));
            }
        }
        while self.patching.len() < PATCHES {
            let rank = |at: &At| far(at) as f32 * PATIENCE - self.since.get(at).map_or(0.0, |t| t.elapsed().as_secs_f32());
            let rested = |at: &At| far(at) <= 1 || self.soon.contains(at) || self.since.get(at).is_none_or(|t| t.elapsed().as_secs_f32() > REST * far(at) as f32);
            let Some(at) = self.stale.keys().filter(|at| ready(self, at) && rested(at)).min_by(|a, b| rank(a).total_cmp(&rank(b))).copied() else { break };
            let Some(around) = self.around(at) else { break };
            let mask = self.stale.remove(&at).unwrap_or(0);
            self.soon.remove(&at);
            new.push(self.patch(at, mask, around, false));
        }

        // Which way it goes, by what was covered lately. Whoever appears somewhere else has not walked there.
        let step = [0, 2].map(|i| (self.me[i] - self.was[i]) as f32);
        self.was = self.me;
        for (d, s) in self.drift.iter_mut().zip(step) {
            *d = if step.iter().all(|s| s.abs() < 8.0) { *d * 0.97 + s } else { 0.0 };
        }
        let pace = self.drift[0].hypot(self.drift[1]);
        let heading = if pace > 1.0 { self.drift.map(|d| (d / pace * AHEAD).round() as i32) } else { [0; 2] };
        let limit = self.margin() - self.making.is_none() as i32;
        if self.order.0 != (radius, limit, heading.into()) {
            let r = radius + limit;
            let mut all: Vec<At> = (-r..=r).flat_map(|z| (-r..=r).map(move |x| (x, z))).filter(|o| outside(*o, radius) <= limit).collect();
            all.sort_by_key(|a| (a.0 - heading[0]).pow(2) + (a.1 - heading[1]).pow(2));
            self.order = ((radius, limit, heading.into()), all);
        }
        self.asked.retain(|at, _| self.meshed.contains_key(at));
        // One at a time for each column, or an older mesh could come last.
        let mut ready: Vec<At> = self.asked.keys().filter(|at| !self.patching.contains(at)).copied().collect();
        ready.sort_unstable_by_key(far);
        for at in ready.into_iter().take(IN_FLIGHT.saturating_sub(self.waiting)) {
            if let Some(around) = self.around(at) {
                self.patching.insert(at);
                new.push(Job::Patch(at, self.asked.remove(&at).unwrap_or(0), around, !self.coarse.contains(&at), true));
            }
        }
        // What one comes near to gets all its faces before land farther off is read.
        let bare = self.coarse.iter().chain(&self.again).filter(|at| (far(at) <= FINE || self.again.contains(at)) && self.meshed.get(at) == Some(&true) && !self.patching.contains(at)).min_by_key(|at| far(at)).copied();
        if self.waiting + new.len() < IN_FLIGHT + 2
            && let Some(at) = bare
            && let Some(around) = self.around(at)
        {
            self.patching.insert(at);
            self.coarse.remove(&at);
            self.again.remove(&at);
            new.push(Job::Regrade(at, around));
        }
        for o in &self.order.1 {
            let at = (center.0 + o.0, center.1 + o.1);
            match self.columns.get(&at) {
                None if self.reading < READS => {
                    self.columns.insert(at, Slot::Loading);
                    self.reading += 1;
                    card.push(Job::Load(at));
                }
                Some(Slot::Ready(_)) if self.waiting + new.len() < IN_FLIGHT && beyond(&at) == 0 && !self.meshed.contains_key(&at) => {
                    if let Some(around) = self.around(at) {
                        self.meshed.insert(at, false);
                        let fine = far(&at) <= FINE || !self.joined;
                        if !fine {
                            self.coarse.insert(at);
                        }
                        new.push(Job::Mesh(at, around, fine));
                    }
                }
                _ => {}
            }
        }
        // What is left behind loses its faces.
        let left: Vec<At> = self.meshed.iter().filter(|(at, there)| **there && self.joined && far(at) >= COARSE && !self.coarse.contains(at) && !self.patching.contains(at) && !self.again.contains(at)).map(|m| *m.0).collect();
        self.coarse.extend(&left);
        news.coarser = left;
        let work = near.len() + new.len();
        if work + card.len() > 0 {
            self.waiting += work;
            let writes = !card.is_empty();
            let mut jobs = self.shared.jobs.lock().unwrap();
            jobs.near.extend(near);
            jobs.rest.extend(new);
            // What is to be seen soon is read before anything is written.
            let (read, write): (Vec<_>, Vec<_>) = card.into_iter().partition(|j| matches!(j, Job::Load(_)));
            read.into_iter().rev().for_each(|j| jobs.card.push_front(j));
            jobs.card.extend(write);
            drop(jobs);
            if work > 0 {
                self.shared.wake.notify_all();
            }
            if writes {
                self.shared.card.notify_one();
            }
        }
        news
    }

    /// Has some of a column's sections meshed anew.
    fn patch(&mut self, at: At, mask: u64, around: Box<Around>, all: bool) -> Job {
        self.patching.insert(at);
        if let Some(under_way) = self.timed.as_mut().and_then(|t| t.1.get_mut(&at)) {
            *under_way = true;
        }
        // What is left for later goes on counting.
        let since = if self.stale.contains_key(&at) { self.since.get(&at).copied() } else { self.since.remove(&at) };
        if let Some(t) = since {
            self.away.insert(at, t);
        }
        Job::Patch(at, mask, around, !self.coarse.contains(&at), all)
    }
    /// Has somebody look for a structure; gives the question back where nobody can.
    pub fn seek(&mut self, q: Quest) -> Option<Quest> {
        match &mut self.making {
            Some(m) => m.seek(q),
            None => Some(q),
        }
    }
    pub fn found(&mut self) -> Vec<(Quest, Answer)> {
        self.making.as_mut().map_or_else(Vec::new, |m| std::mem::take(&mut m.found))
    }
    /// Has the missing columns in range made, and takes in those that are.
    fn make(&mut self, center: At, radius: i32) {
        let spare = self.spare();
        let Some(making) = &mut self.making else { return };
        let (columns, order) = (&self.columns, &self.order.1);
        let reach = 1 + if self.keep { spare } else { 0 };
        let wanted = || order.iter().filter(|o| outside(**o, radius) <= reach).map(|o| (center.0 + o.0, center.1 + o.1)).filter(|at| matches!(columns.get(at), Some(Slot::New)));
        let world = |at: At| match columns.get(&at) {
            Some(Slot::Ready(c)) => Place::Ready(c.clone()),
            Some(Slot::New) => Place::New,
            _ => Place::Unknown,
        };
        match making.update(center, |o| outside(o, radius) - spare, wanted, world) {
            Ok(made) => for c in made {
                let at = (c.x, c.z);
                // Left behind meanwhile, it is made again when one comes back.
                if matches!(self.columns.get(&at), Some(Slot::New)) {
                    self.columns.insert(at, Slot::Ready(Arc::new(c)));
                    if self.keep && self.held.is_none() {
                        self.unsaved.insert(at, Kind::Made);
                    }
                }
            },
            Err(e) => {
                crate::platform::log(&format!("no new land: {e}"));
                self.making = None;
                self.order.0.0 = -1;
                self.columns.values_mut().filter(|s| matches!(s, Slot::New)).for_each(|s| *s = Slot::Missing);
            }
        }
    }
}

impl World for Stream {
    fn block(&self, x: i32, y: i32, z: i32) -> Option<u16> {
        let c = self.column(x >> 4, z >> 4)?;
        let y = y - self.shared.header.min_section * 16;
        if y < 0 {
            return None;
        }
        Some(match c.sections.get(y as usize / S) {
            Some(Some(s)) => s.blocks[index((x & 15) as usize, y as usize % S, (z & 15) as usize)],
            _ => 0,
        })
    }
    fn probe(&self, places: &[[i32; 3]], each: &mut dyn FnMut([i32; 3], u16)) {
        let Some(c) = places.first().and_then(|p| self.column(p[0] >> 4, p[2] >> 4)) else { return };
        let floor = self.shared.header.min_section * 16;
        for &p in places.iter().filter(|p| p[1] >= floor) {
            let y = (p[1] - floor) as usize;
            if let Some(Some(s)) = c.sections.get(y / S) {
                let id = s.blocks[index((p[0] & 15) as usize, y % S, (p[2] & 15) as usize)];
                if id != 0 {
                    each(p, id);
                }
            }
        }
    }
    fn any(&self, from: [i32; 3], to: [i32; 3], wanted: std::ops::RangeInclusive<u16>) -> bool {
        let floor = self.shared.header.min_section * 16;
        // What of a run lies in such sixteen.
        let part = |i: usize, n: i32| (from[i].max(n * 16) - n * 16) as usize..=(to[i].min(n * 16 + 15) - n * 16) as usize;
        !wanted.is_empty() && (from[2] >> 4..=to[2] >> 4).any(|cz| (from[0] >> 4..=to[0] >> 4).any(|cx| {
            let Some(c) = self.column(cx, cz) else { return false };
            (from[1].max(floor)..=to[1]).any(|y| {
                let y = (y - floor) as usize;
                let Some(Some(s)) = c.sections.get(y / S) else { return false };
                part(2, cz).any(|z| {
                    let row = index(0, y % S, z);
                    s.blocks[row + part(0, cx).start()..=row + part(0, cx).end()].iter().any(|b| wanted.contains(b))
                })
            })
        }))
    }
    fn light(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        let Some(c) = self.column(x >> 4, z >> 4) else { return (0, 0) };
        let y = y - self.shared.header.min_section * 16;
        if y < 0 {
            return (0, 0);
        }
        match c.sections.get(y as usize / S) {
            Some(Some(s)) => {
                let l = s.light[index((x & 15) as usize, y as usize % S, (z & 15) as usize)];
                (l >> 4, l & 15)
            }
            _ => (15, 0),
        }
    }
    fn biome(&self, p: [i32; 3]) -> u8 {
        self.column(p[0] >> 4, p[2] >> 4).map_or(format::NOWHERE, |c| c.biome(p, self.shared.header.min_section))
    }
    fn built(&self, p: [i32; 3]) -> Option<&str> {
        let c = self.column(p[0] >> 4, p[2] >> 4)?;
        c.built.iter().find(|b| (0..3).all(|i| (b.lo[i]..=b.hi[i]).contains(&p[i]))).map(|b| b.what.as_str())
    }
    fn top(&self, x: i32, z: i32) -> Option<i32> {
        let c = self.column(x >> 4, z >> 4)?;
        Some((self.shared.header.min_section + c.sections.iter().rposition(Option::is_some).map_or(0, |i| i as i32 + 1)) * 16)
    }
    fn lively(&self, x: i32, z: i32) -> u64 {
        self.column(x, z).map_or(0, |c| c.lively)
    }
    fn treasure(&self, p: [i32; 3]) -> Option<[i32; 3]> {
        const FAR: i32 = 12;
        let c = [p[0] >> 4, p[2] >> 4];
        let all = (-FAR..=FAR).flat_map(|z| (-FAR..=FAR).map(move |x| (c[0] + x, c[1] + z))).filter_map(|(x, z)| self.column(x, z));
        let sunk = all.flat_map(|c| &c.built).filter(|b| b.what.starts_with("shipwreck") || b.what.starts_with("ocean_ruin"));
        sunk.map(|b| [(b.lo[0] + b.hi[0]) / 2, p[1], (b.lo[2] + b.hi[2]) / 2]).min_by_key(|t| (t[0] - p[0]).pow(2) + (t[2] - p[2]).pow(2))
    }
    fn dwellers(&self, x: i32, z: i32) -> &[format::Dweller] {
        self.column(x, z).map_or(&[], |c| &c.dwellers)
    }
    fn grass(&self, x: i32, z: i32) -> Option<[u8; 3]> {
        Some(self.column(x >> 4, z >> 4)?.tints[((z & 15) >> 2) as usize * 4 + ((x & 15) >> 2) as usize][0])
    }
    fn blocks(&self) -> &Blocks {
        &self.blocks
    }
    fn heights(&self) -> (i32, i32) {
        let h = &self.shared.header;
        (h.min_section * 16, (h.min_section + h.sections as i32) * 16)
    }
}
impl Stream {
    /// Has something done to a column and its neighbours, and sees to what is to be meshed and written for it.
    /// `quiet`: nobody waits to see it; `by_me`: it is within reach.
    fn work<R>(&mut self, middle: (i32, i32), quiet: bool, by_me: bool, f: impl FnOnce(&Blocks, &mut Area) -> (R, bool)) -> R {
        let place = |i: usize| (middle.0 + i as i32 % 3 - 1, middle.1 + i as i32 / 3 - 1);
        // Taken out rather than copied: a column nobody else holds is then changed where it is.
        let mut old: [Option<Arc<Column>>; 9] = Default::default();
        let columns = std::array::from_fn(|i| {
            let slot = self.columns.get_mut(&place(i))?;
            if let Slot::Ready(c) = &slot
                && self.held.as_ref().is_some_and(|h| !h.contains_key(&place(i)))
            {
                old[i] = Some(c.clone());
            }
            match std::mem::replace(slot, Slot::Missing) {
                Slot::Ready(c) => Some(c),
                other => {
                    *slot = other;
                    None
                }
            }
        });
        let (floor, top) = self.heights();
        let mut area = Area::new(columns, middle, floor, top - floor);
        let (done, seen) = f(&self.blocks, &mut area);
        for (i, c) in area.columns.into_iter().enumerate() {
            let Some(c) = c else { continue };
            self.columns.insert(place(i), Slot::Ready(c));
            if area.stale[i] != 0 && seen {
                *self.stale.entry(place(i)).or_insert(0) |= area.stale[i];
                if area.shaped[i] != 0 && by_me {
                    *self.near.entry(place(i)).or_insert(0) |= area.shaped[i];
                }
                self.since.entry(place(i)).or_insert_with(Instant::now);
                if !quiet {
                    self.soon.insert(place(i));
                }
            }
            if area.changed[i] {
                match &mut self.held {
                    Some(h) => _ = old[i].take().map(|c| h.insert(place(i), c)),
                    None => {
                        let kind = if by_me || !quiet { Kind::Mine } else { Kind::Grown };
                        let k = self.unsaved.entry(place(i)).or_insert(kind);
                        *k = kind.max(*k);
                    }
                }
            }
        }
        done
    }
}
impl Land for Stream {
    fn set(&mut self, x: i32, y: i32, z: i32, id: u16) -> bool {
        let before = self.block(x, y, z);
        // Much of what goes on in a block is not to be seen: how old a leaf is, or how far from its trunk.
        let states = &self.shared.models.states;
        let alike = before.is_some_and(|b| states[b as usize].looks_like(&states[id as usize]));
        let by_me = [x, y, z].iter().zip(self.me).all(|(a, b)| (a - b).abs() <= HOT);
        let fluid = |id: u16| self.blocks.get(id).fluid;
        let quiet = self.nature || fluid(id) || before.is_some_and(fluid);
        let done = self.work((x >> 4, z >> 4), quiet, by_me, |blocks, area| (area.set(blocks, x, y, z, id), !alike));
        self.dim.extend(done.flatten().map(|d| (d, quiet)));
        done.is_some()
    }
    fn lighten(&mut self) {
        let mut all = std::mem::take(&mut self.dim);
        while let Some(&(d, _)) = all.first() {
            let middle = (d.at[0] >> 4, d.at[2] >> 4);
            let mut quiet = true;
            let mine: Vec<Dim> = all
                .extract_if(.., |d| (d.0.at[0] >> 4, d.0.at[2] >> 4) == middle)
                .map(|d| {
                    quiet &= d.1;
                    d.0
                })
                .collect();
            self.work(middle, quiet, false, |blocks, area| (area.relight(blocks, &mine), true));
        }
    }
    fn world(&self) -> &dyn World {
        self
    }
    fn nature(&mut self, on: bool) {
        self.nature = on;
    }
    fn unlock(&mut self, at: [i32; 3]) -> Option<String> {
        let place = (at[0] >> 4, at[2] >> 4);
        let Some(Slot::Ready(c)) = self.columns.get_mut(&place) else { return None };
        let i = c.loot.iter().position(|l| l.0 == at)?;
        match &mut self.held {
            Some(h) => _ = h.entry(place).or_insert_with(|| c.clone()),
            None => _ = self.unsaved.insert(place, Kind::Mine),
        }
        let table = Arc::make_mut(c).loot.swap_remove(i).1;
        Some(table)
    }
}

/// As slow as the console is, for trying things out on a PC: how many times the work takes there.
fn drag(begin: Instant) {
    drag_by("SLOW", begin);
}
#[cfg(not(target_os = "vita"))]
pub fn drag_by(how: &str, begin: Instant) {
    if let Some(slow) = std::env::var(how).ok().and_then(|s| s.parse::<f32>().ok()) {
        std::thread::sleep(begin.elapsed().mul_f32(slow - 1.0));
    }
}
#[cfg(target_os = "vita")]
pub fn drag_by(_: &str, _: Instant) {}

/// Meshes, nothing else, so that a change never waits for the card.
fn work(shared: &Shared, send: &Sender<Done>) {
    let mut mesher = Mesher::default();
    let h = &shared.header;
    let patch = |mesher: &mut Mesher, at: At, mask: u64, around: &Around, fine: bool, dark: bool| {
        let start = Instant::now();
        let all = (0..h.sections as usize).filter(|sy| mask >> sy & 1 != 0).map(|sy| {
            let begin = Instant::now();
            let m = mesh(shared, mesher, at, around, sy, dark, fine);
            drag(begin);
            (sy, m)
        });
        let all = all.collect();
        Done::Patch(at, all, start.elapsed().as_secs_f32())
    };
    // Between two sections there is time for what cannot wait. False when nobody listens any more.
    let aside = |mesher: &mut Mesher| {
        while let Some(Job::Patch(at, mask, around, fine, dark)) = { shared.jobs.lock().unwrap().near.pop_front() } {
            if send.send(patch(mesher, at, mask, &around, fine, dark)).is_err() {
                return false;
            }
        }
        true
    };
    loop {
        let job = {
            let mut jobs = shared.jobs.lock().unwrap();
            loop {
                if jobs.near.is_empty()
                    && let Some(w) = jobs.far.pop_front()
                {
                    break Job::MeshFar(Box::new(w));
                }
                match jobs.near.pop_front().or_else(|| jobs.rest.pop_front()) {
                    Some(j) => break j,
                    None => jobs = shared.wake.wait(jobs).unwrap(),
                }
            }
        };
        let done = match job {
            Job::Mesh(at, around, fine) => {
                let (mut runs, mut all) = (Vec::new(), Vec::new());
                for sy in 0..h.sections as usize {
                    if !aside(&mut mesher) {
                        return;
                    }
                    let begin = Instant::now();
                    all.push(mesh(shared, &mut mesher, at, &around, sy, false, fine));
                    if around[4].as_ref().is_some_and(|c| c.sections.get(sy).is_some_and(Option::is_some)) {
                        let corner = [at.0 * 16, (h.min_section + sy as i32) * 16, at.1 * 16];
                        mesher.padded.runs(&shared.models, |p| runs.push(std::array::from_fn(|i| corner[i] + p[i])));
                    }
                    drag(begin);
                }
                Done::Mesh(at, all, runs)
            }
            Job::MeshFar(w) => {
                let Some(looks) = &shared.looks else { continue };
                let begin = Instant::now();
                let w = far::work(*w, &shared.models, looks, h.min_section * 16);
                drag(begin);
                Done::Far(w.key(), Afar::Meshed(w))
            }
            Job::Regrade(at, around) => {
                let mut all = Vec::new();
                for sy in 0..h.sections as usize {
                    if !aside(&mut mesher) {
                        return;
                    }
                    let begin = Instant::now();
                    all.push(mesh(shared, &mut mesher, at, &around, sy, false, true));
                    drag(begin);
                }
                Done::Regrade(at, all)
            }
            Job::Patch(at, mask, around, fine, dark) => patch(&mut mesher, at, mask, &around, fine, dark),
            Job::Load(_) | Job::Put(..) | Job::Save(_) | Job::LoadFar(_) | Job::PutFar(_) => continue,
        };
        if send.send(done).is_err() {
            return;
        }
    }
}
/// Reads and writes columns and the player's side of the game.
fn tend_card(shared: &Shared, send: &Sender<Done>, file: File) {
    let mut file = BufReader::with_capacity(64 << 10, file);
    let mut tables = Tables::new();
    let (h, store) = (&shared.header, shared.store.as_ref());
    let mut full = false;
    loop {
        let job = {
            let mut jobs = shared.jobs.lock().unwrap();
            loop {
                match jobs.card.pop_front() {
                    Some(j) => break j,
                    None => jobs = shared.card.wait(jobs).unwrap(),
                }
            }
        };
        let begin = Instant::now();
        let clock = |what: usize, from: Instant| {
            shared.card_times[what].fetch_add(1, Relaxed);
            shared.card_times[what + 1].fetch_add(from.elapsed().as_micros() as u32, Relaxed);
        };
        let mut done = match job {
            Job::Load(at) => Done::Load(at, match store.and_then(|s| s.load(at.0, at.1, h, &mut tables)) {
                Some((mut c, old)) => {
                    // The land's greens are the world file's to say: a newer one may have others.
                    if old && let Ok(Some(fresh)) = format::read_column(&mut file, h, at.0, at.1) {
                        c.tints = fresh.tints;
                        // What was changed before 0.7 does not know who lives there.
                        if c.biomes.is_none() {
                            (c.biomes, c.dwellers, c.built) = (fresh.biomes, fresh.dwellers, fresh.built);
                        }
                    }
                    Ok(Some(c))
                }
                None => format::read_column(&mut file, h, at.0, at.1),
            }),
            Job::Put(at, c, kind) => {
                if let Some(s) = store {
                    s.put(&c, kind);
                }
                Done::Put(at)
            }
            Job::LoadFar(key) => Done::Far(key, store.and_then(|s| far::unpack(&s.load_far(key)?)).map_or(Afar::Absent, |(exact, cells)| Afar::Kept(exact, cells))),
            Job::PutFar(tiles) => {
                // It is made again if it is not there.
                let tiles: Vec<_> = tiles.iter().map(|(key, exact, cells)| (*key, far::pack(*exact, cells))).collect();
                if let Some(Err(e)) = store.map(|s| s.put_far(&tiles)) {
                    crate::platform::log(&format!("far land not kept: {e}"));
                }
                continue;
            }
            Job::Save(text) => {
                full = false;
                Done::Save(store.map_or(Ok(()), |s| s.save(&text)))
            }
            _ => continue,
        };
        if let Done::Load(_, Ok(Some(c))) = &mut done {
            c.enliven(&shared.blocks.lives);
        }
        clock(match done {
            Done::Load(..) => 0,
            Done::Put(_) => 2,
            _ => 4,
        }, begin);
        drag(begin);
        if send.send(done).is_err() {
            return;
        }
        // New land is written when nobody waits for anything. Once that failed it is left until the player saves.
        let idle = shared.jobs.lock().unwrap().card.is_empty();
        let begin = Instant::now();
        match store.filter(|_| !full).map(|s| s.tidy(idle)) {
            Some(Ok(true)) => clock(4, begin),
            Some(Err(e)) => {
                full = true;
                if send.send(Done::Full(e)).is_err() {
                    return;
                }
            }
            _ => {}
        }
    }
}

/// A section's mesh; without `all` a dark one is held back.
fn mesh(shared: &Shared, mesher: &mut Mesher, at: At, around: &Around, sy: usize, all: bool, fine: bool) -> Mesh {
    let refs: [Option<&Column>; 9] = std::array::from_fn(|i| around[i].as_deref());
    let middle = refs[4].expect("the column being meshed");
    if middle.sections.get(sy).is_none_or(Option::is_none) {
        return Mesh::default();
    }
    mesher.padded.fill(&refs, sy, shared.models.edge);
    let corner = [at.0 * 16, (shared.header.min_section + sy as i32) * 16, at.1 * 16];
    let base = corner.map(|b| b - origin(b));
    if all { mesher.build(&shared.models, base, &middle.tints, fine) } else { mesher.glance(&shared.models, base, &middle.tints, fine) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_vita_core::format::{OPAQUE, Section, State};
    /// Seventeen columns squared with a floor of stone, all meshed, and where that is saved.
    fn land(name: &str) -> (Stream, String) {
        let root = std::env::temp_dir().join(format!("hvw-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let state = |name: &str, opacity, flags| State { name: name.into(), opacity, flags, ..Default::default() };
        let header = Header { sections: 4, min_x: -10, min_z: -10, size_x: 21, size_z: 21, states: vec![state("air", 0, 0), state("stone", 15, OPAQUE), state("leaves[distance=1]", 1, 0), state("leaves[distance=2]", 1, 0)], ..Default::default() };
        let mut floor = Section::new(0);
        floor.blocks.fill(1);
        let columns: Vec<Column> = (0..441).map(|i| Column { x: i % 21 - 10, z: i / 21 - 10, sections: vec![Some(floor.clone()), Some(Section::new(15)), None, None], ..Default::default() }).collect();
        let path = root.join("world.hvw");
        format::write(&mut File::create(&path).unwrap(), header.clone(), &columns).unwrap();
        let header = format::read_header(&mut File::open(&path).unwrap()).unwrap();
        let (blocks, models) = (Arc::new(Blocks::new(&header.states)), Arc::new(Models::new(header.states.clone(), 16, Vec::new())));
        let root = root.to_str().unwrap().to_string();
        let store = Store::open(&root, &Store::given(&header), &header, blocks.clone()).unwrap();
        let mut s = Stream::new(path.to_str().unwrap(), Arc::new(header), models, blocks, Some(store), None).unwrap();
        until(&mut s, |s, _| s.settled((0, 0), 8));
        (s, root)
    }
    fn until(s: &mut Stream, done: impl Fn(&Stream, &News) -> bool) {
        let begin = Instant::now();
        loop {
            let news = s.update((0, 0), 8);
            if done(s, &news) {
                return;
            }
            assert!(begin.elapsed().as_secs() < 20, "it never comes");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    #[test]
    fn a_block_put_down_is_seen_before_what_changed_far_away() {
        let (mut s, _) = land("order");
        s.me = [8, 16, 8];
        for i in 0..144 {
            assert!(s.set((i % 12 - 6) * 16 + 5, 20, (i / 12 - 6) * 16 + 5, 1));
        }
        assert!(s.set(9, 16, 9, 1));
        s.time(Instant::now(), [(0, 0)]);
        until(&mut s, |_, news| news.echo.is_some());
        assert!(s.stale.len() > 100, "{} columns were still to come", s.stale.len());
        until(&mut s, |s, _| s.settled((0, 0), 8));
    }
    #[test]
    fn a_change_that_nobody_can_see_is_kept_but_not_drawn_again() {
        let (mut s, _) = land("alike");
        assert!(s.set(40, 17, 40, 2));
        until(&mut s, |s, _| s.settled((0, 0), 8));
        assert!(s.set(40, 17, 40, 3));
        assert_eq!((s.block(40, 17, 40), s.settled((0, 0), 8)), (Some(3), true));
        assert!(s.set(40, 17, 40, 0) && !s.settled((0, 0), 8));
    }
    #[test]
    fn a_block_is_found_to_be_about_in_whichever_column_it_lies() {
        let (mut s, _) = land("any");
        let at = [-17, 33, 16];
        assert!(s.set(at[0], at[1], at[2], 3));
        for (from, to, there) in [([-40, 30, -8], [8, 36, 40], true), (at, at, true), ([-16, 30, -8], [8, 36, 40], false), ([-40, 34, -8], [8, 36, 40], false), ([-40, 30, -8], [8, 36, 15], false)] {
            assert_eq!(s.any(from, to, 2..=3), there, "{from:?} to {to:?}");
        }
        #[allow(clippy::reversed_empty_ranges)]
        let none = 1..=0;
        assert!(!s.any([-40, 0, -8], [8, 36, 40], none));
    }
    #[test]
    fn the_view_is_as_round_as_the_originals() {
        // By its rule (|x| - 1)² + (|z| - 1)² < 8²: 49 + 0, 64 + 0, 36 + 25, 36 + 36.
        let within = [(8, 0), (-9, 0), (7, -6), (7, 7)].map(|o| outside(o, 8) == 0);
        assert_eq!(within, [true, false, true, false]);
        assert_eq!([(-9, 0), (7, 7), (8, 8), (0, 12)].map(|o| outside(o, 8)), [1, 1, 2, 4]);
    }
    #[test]
    fn what_is_not_to_last_is_taken_back_and_never_written() {
        let (mut s, root) = land("undo");
        assert!(s.set(3, 17, 3, 1));
        s.hold();
        assert!(s.set(4, 17, 4, 1) && s.set(3, 17, 3, 0) && s.set(4, 15, 4, 0));
        s.undo();
        assert_eq!([[3, 17, 3], [4, 17, 4], [4, 15, 4]].map(|p| s.block(p[0], p[1], p[2])), [Some(1), Some(0), Some(1)]);
        assert_eq!(s.light(4, 17, 4), (15, 0));
        s.save(String::new());
        until(&mut s, |s, _| s.saved() && s.settled((0, 0), 8));
        let h = s.shared.header.clone();
        let kept = Store::open(&root, &Store::given(&h), &h, s.blocks.clone()).unwrap().load(0, 0, &h, &mut Tables::new()).unwrap().0;
        let above = kept.sections[1].as_ref().unwrap();
        assert_eq!((above.blocks[index(3, 1, 3)], above.blocks[index(4, 1, 4)]), (1, 0));
    }
}
