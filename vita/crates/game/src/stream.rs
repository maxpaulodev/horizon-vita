//! The world in memory: loads and meshes columns on two worker threads, nearest first, takes changes to blocks, and
//! writes changed columns to the memory card. Where the world file ends, new land is made (`making`).
use crate::making::{Making, Place, Recipe};
use crate::store::{Store, Tables};
use horizon_vita_core::blocks::{Blocks, Land, World};
use horizon_vita_core::edit::Area;
use horizon_vita_core::format::{self, Column, Header, S, index};
use horizon_vita_core::mesh::{Mesh, Mesher, Models, origin};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::hash::{BuildHasherDefault, Hasher};
use std::io::BufReader;
use std::sync::mpsc::{Receiver, Sender, channel};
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
    /// Some sections of a column, a bit each.
    Patch(At, u64, Box<Around>, bool),
    /// A column again, with more or fewer faces.
    Regrade(At, Box<Around>, bool),
    /// A column, and whether the player changed it.
    Save(At, Arc<Column>, bool),
    Game(String),
}
enum Done {
    Load(At, std::io::Result<Option<Column>>),
    /// With the liquids in it that have somewhere to run.
    Mesh(At, Vec<Mesh>, Vec<[i32; 3]>),
    /// With the seconds it took.
    Patch(At, Vec<(usize, Mesh)>, f32),
    Regrade(At, Vec<Mesh>),
    Save(Option<At>, std::io::Result<()>),
}
/// What waits for a worker. Few enough at a time that what comes first is decided late, by what is then near.
#[derive(Default)]
struct Jobs {
    /// Changes of shape near the player, which go before all else, even in the middle of a column.
    near: VecDeque<Job>,
    rest: VecDeque<Job>,
    /// What has to do with the card, for the thread that does nothing else.
    card: VecDeque<Job>,
}
struct Shared {
    jobs: Mutex<Jobs>,
    wake: Condvar,
    card: Condvar,
    header: Arc<Header>,
    models: Arc<Models>,
    blocks: Arc<Blocks>,
    store: Option<Store>,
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

/// What an update brings for the renderer.
#[derive(Default)]
pub struct News {
    pub fresh: Vec<(At, Vec<Mesh>)>,
    pub patched: Vec<(At, Vec<(usize, Mesh)>)>,
    pub regraded: Vec<(At, Vec<Mesh>)>,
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
    /// Those that changed shape near the player.
    near: Map<u64>,
    patching: Set,
    /// Where the player is.
    pub me: [i32; 3],
    /// Since when the oldest change of a column has waited to be meshed, and of those that are being meshed.
    since: Map<Instant>,
    away: Map<Instant>,
    /// What is being timed: since when, and the columns still to be seen, with whether their mesh is under way.
    timed: Option<(Instant, Map<bool>)>,
    /// Sections meshed because of changes, and the seconds that took.
    pub meshing: (usize, f32),
    /// While nothing is to last: the columns that were changed, as they were.
    held: Option<Map<Arc<Column>>>,
    /// Sections that were held back and are now looked for.
    asked: Map<u64>,
    /// Changed or new columns, by how many updates ago and whether the player changed them, and those being written.
    unsaved: Map<(u32, bool)>,
    saving: Set,
    /// The player's side of the game to write next, and whether one is being written.
    game: Option<String>,
    writing: bool,
    /// Meshes under way.
    waiting: usize,
    /// Columns being read.
    reading: usize,
    making: Option<Making>,
    /// Whether new land is written to the card.
    pub keep: bool,
    /// Offsets by distance, for the radius in `.0`.
    order: (i32, Vec<At>),
    pub errors: usize,
    /// Why the last write failed.
    pub trouble: Option<String>,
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
/// Columns that are read at once, and those that are written.
const READS: usize = 6;
const WRITES: usize = 2;
/// Columns this near get all their faces, those this far away keep only the ones for the view from afar: that saves
/// more than half of the memory the GPU needs.
const FINE: i32 = 4;
const COARSE: i32 = 6;
/// Rings of land beyond the view that are made while there is time, for when one walks there.
const SPARE: i32 = 2;
/// Updates a changed column waits for further changes before it is written: about three seconds.
const REST: u32 = 180;

impl Stream {
    pub fn new(path: &str, header: Arc<Header>, models: Arc<Models>, blocks: Arc<Blocks>, store: Option<Store>, land: Option<Recipe>) -> std::io::Result<Self> {
        let shared = Arc::new(Shared { jobs: Mutex::default(), wake: Condvar::new(), card: Condvar::new(), header, models, blocks: blocks.clone(), store });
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
            keep: true,
            done,
            columns: Grid::default(),
            meshed: Map::default(),
            coarse: Set::default(),
            stale: Map::default(),
            near: Map::default(),
            me: [0; 3],
            patching: Set::default(),
            since: Map::default(),
            away: Map::default(),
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
            order: (-1, Vec::new()),
            errors: 0,
            trouble: None,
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
        self.waiting == 0 && self.reading == 0 && self.saving.is_empty() && self.stale.is_empty() && self.near.is_empty() && self.asked.is_empty() && (-radius..=radius).all(|z| (-radius..=radius).all(|x| self.settled_at((center.0 + x, center.1 + z))))
    }
    fn settled_at(&self, at: At) -> bool {
        matches!(self.columns.get(&at), Some(Slot::Missing)) || self.meshed.get(&at) == Some(&true)
    }
    /// Whether nothing is left to write.
    #[cfg(not(target_os = "vita"))]
    pub fn saved(&self) -> bool {
        self.unsaved.is_empty() && self.saving.is_empty() && self.game.is_none() && !self.writing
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

    /// Whether there is land beyond what the file holds, and how many columns of it were made since the start.
    pub fn makes(&self) -> bool {
        self.making.is_some()
    }
    /// With them the grounds made, and the seconds that took on all threads together: ground, furnishing and light.
    pub fn made(&self) -> (usize, usize, [f32; 3]) {
        self.making.as_ref().map_or_else(Default::default, |m| (m.count, m.grounds_made, m.seconds))
    }
    /// How far around the view columns are kept.
    fn margin(&self) -> i32 {
        if self.making.is_some() { 2 + SPARE } else { 2 }
    }
    /// Writes the player's side of the game when the workers get to it.
    pub fn save_game(&mut self, text: String) {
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
    /// Has all changes written at the next update.
    pub fn save_now(&mut self) {
        self.unsaved.values_mut().for_each(|a| a.0 = REST);
    }

    /// Takes finished work and hands out more.
    pub fn update(&mut self, center: At, radius: i32) -> News {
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
                Done::Save(at, result) => {
                    match at {
                        Some(at) => _ = self.saving.remove(&at),
                        None => self.writing = false,
                    }
                    match result {
                        Ok(()) => self.trouble = None,
                        Err(e) => {
                            if self.trouble.is_none() {
                                crate::platform::log(&format!("could not save: {e}"));
                            }
                            self.trouble = Some(e.to_string());
                            if let Some(at) = at {
                                // Tried again after the usual rest.
                                self.unsaved.entry(at).or_insert((0, true));
                            }
                        }
                    }
                }
            }
        }
        let far = |at: &At| (at.0 - center.0).abs().max((at.1 - center.1).abs());
        news.gone = self.meshed.keys().filter(|a| far(a) > radius + 1).copied().collect();
        for at in &news.gone {
            self.meshed.remove(at);
            self.coarse.remove(at);
        }
        if let Some((_, left)) = &mut self.timed {
            left.retain(|at, _| self.meshed.contains_key(at));
        }
        news.echo = self.timed.take_if(|t| t.1.is_empty()).map(|t| t.0.elapsed().as_secs_f32());
        self.make(center, radius);
        let (mut card, mut new) = (Vec::new(), Vec::new());
        let keep = radius + self.margin();
        self.unsaved.values_mut().for_each(|u| u.0 += 1);
        // Few at a time and the oldest first: what changes again while it waits is written once.
        while self.held.is_none() && self.saving.len() < WRITES {
            let due = |(at, u): &(&At, &(u32, bool))| (u.0 > REST || far(at) > keep) && !self.saving.contains(at) && matches!(self.columns.get(at), Some(Slot::Ready(_)));
            let Some((at, changed)) = self.unsaved.iter().filter(due).max_by_key(|(_, u)| u.0).map(|(at, u)| (*at, u.1)) else { break };
            let Some(Slot::Ready(c)) = self.columns.get(&at) else { break };
            card.push(Job::Save(at, c.clone(), changed));
            self.saving.insert(at);
            self.unsaved.remove(&at);
        }
        if !self.writing && let Some(text) = self.game.take() {
            self.writing = true;
            card.push(Job::Game(text));
        }
        // A column still being read stays until it arrives, a changed one until it is written.
        let (unsaved, saving) = (&self.unsaved, &self.saving);
        self.columns.retain(|at, s| far(at) <= keep || matches!(s, Slot::Loading) || unsaved.contains_key(at) || saving.contains(at));

        // Changes come before new land: those of shape near the player at once, the others by how near they are and
        // how long they have waited.
        self.stale.retain(|at, _| self.meshed.contains_key(at));
        self.near.retain(|at, _| self.meshed.contains_key(at));
        self.since.retain(|at, _| self.stale.contains_key(at) || self.near.contains_key(at));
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
                near.push(self.patch(at, mask, around));
            }
        }
        while self.patching.len() < PATCHES {
            let rank = |at: &At| far(at) as f32 * PATIENCE - self.since.get(at).map_or(0.0, |t| t.elapsed().as_secs_f32());
            let Some(at) = self.stale.keys().filter(|at| ready(self, at)).min_by(|a, b| rank(a).total_cmp(&rank(b))).copied() else { break };
            let Some(around) = self.around(at) else { break };
            let mask = self.stale.remove(&at).unwrap_or(0);
            new.push(self.patch(at, mask, around));
        }

        if self.order.0 != radius {
            let r = radius + self.margin() - self.making.is_none() as i32;
            let mut all: Vec<At> = (-r..=r).flat_map(|z| (-r..=r).map(move |x| (x, z))).collect();
            all.sort_by_key(|a| a.0 * a.0 + a.1 * a.1);
            self.order = (radius, all);
        }
        self.asked.retain(|at, _| self.meshed.contains_key(at));
        // One at a time for each column, or an older mesh could come last.
        let mut ready: Vec<At> = self.asked.keys().filter(|at| !self.patching.contains(at)).copied().collect();
        ready.sort_unstable_by_key(far);
        for at in ready.into_iter().take(IN_FLIGHT.saturating_sub(self.waiting)) {
            if let Some(around) = self.around(at) {
                self.patching.insert(at);
                new.push(Job::Patch(at, self.asked.remove(&at).unwrap_or(0), around, !self.coarse.contains(&at)));
            }
        }
        // What one comes near to gets all its faces before land farther off is read.
        let bare = self.coarse.iter().filter(|at| far(at) <= FINE && self.meshed.get(at) == Some(&true) && !self.patching.contains(at)).min_by_key(|at| far(at)).copied();
        if self.waiting + new.len() < IN_FLIGHT + 2
            && let Some(at) = bare
            && let Some(around) = self.around(at)
        {
            self.patching.insert(at);
            self.coarse.remove(&at);
            new.push(Job::Regrade(at, around, true));
        }
        for o in &self.order.1 {
            if self.waiting + new.len() >= IN_FLIGHT {
                break;
            }
            let at = (center.0 + o.0, center.1 + o.1);
            match self.columns.get(&at) {
                None if self.reading < READS => {
                    self.columns.insert(at, Slot::Loading);
                    self.reading += 1;
                    card.push(Job::Load(at));
                }
                Some(Slot::Ready(_)) if far(&at) <= radius && !self.meshed.contains_key(&at) => {
                    if let Some(around) = self.around(at) {
                        self.meshed.insert(at, false);
                        let fine = far(&at) <= FINE;
                        if !fine {
                            self.coarse.insert(at);
                        }
                        new.push(Job::Mesh(at, around, fine));
                    }
                }
                _ => {}
            }
        }
        // What is left behind loses its faces, a column at a time.
        if self.waiting + new.len() < IN_FLIGHT {
            let wrong = |at: &At| !self.coarse.contains(at) && far(at) >= COARSE;
            let next = self.meshed.iter().filter(|m| *m.1 && wrong(m.0) && !self.patching.contains(m.0)).map(|m| *m.0).next();
            if let Some(at) = next
                && let Some(around) = self.around(at)
            {
                self.patching.insert(at);
                self.coarse.insert(at);
                new.push(Job::Regrade(at, around, false));
            }
        }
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
    fn patch(&mut self, at: At, mask: u64, around: Box<Around>) -> Job {
        self.patching.insert(at);
        if let Some(under_way) = self.timed.as_mut().and_then(|t| t.1.get_mut(&at)) {
            *under_way = true;
        }
        // What is left for later goes on counting.
        let since = if self.stale.contains_key(&at) { self.since.get(&at).copied() } else { self.since.remove(&at) };
        if let Some(t) = since {
            self.away.insert(at, t);
        }
        Job::Patch(at, mask, around, !self.coarse.contains(&at))
    }
    /// Has the missing columns in range made, and takes in those that are.
    fn make(&mut self, center: At, radius: i32) {
        let Some(making) = &mut self.making else { return };
        let (columns, order) = (&self.columns, &self.order.1);
        let reach = radius + 1 + if self.keep { SPARE } else { 0 };
        let wanted = || order.iter().filter(|o| o.0.abs().max(o.1.abs()) <= reach).map(|o| (center.0 + o.0, center.1 + o.1)).filter(|at| matches!(columns.get(at), Some(Slot::New)));
        let world = |at: At| match columns.get(&at) {
            Some(Slot::Ready(c)) => Place::Ready(c.clone()),
            Some(Slot::New) => Place::New,
            _ => Place::Unknown,
        };
        match making.update(center, radius + SPARE, wanted, world) {
            Ok(made) => for c in made {
                let at = (c.x, c.z);
                // Left behind meanwhile, it is made again when one comes back.
                if matches!(self.columns.get(&at), Some(Slot::New)) {
                    self.columns.insert(at, Slot::Ready(Arc::new(c)));
                    if self.keep && self.held.is_none() {
                        self.unsaved.insert(at, (0, false));
                    }
                }
            },
            Err(e) => {
                crate::platform::log(&format!("no new land: {e}"));
                self.making = None;
                self.order.0 = -1;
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
impl Land for Stream {
    fn set(&mut self, x: i32, y: i32, z: i32, id: u16) -> bool {
        let middle = (x >> 4, z >> 4);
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
        let done = area.set(&self.blocks, x, y, z, id);
        for (i, c) in area.columns.into_iter().enumerate() {
            let Some(c) = c else { continue };
            self.columns.insert(place(i), Slot::Ready(c));
            if area.stale[i] != 0 {
                *self.stale.entry(place(i)).or_insert(0) |= area.stale[i];
                if area.shaped[i] != 0 && done && [x, y, z].iter().zip(self.me).all(|(a, b)| (a - b).abs() <= HOT) {
                    *self.near.entry(place(i)).or_insert(0) |= area.shaped[i];
                }
                self.since.entry(place(i)).or_insert_with(Instant::now);
            }
            if area.changed[i] {
                match &mut self.held {
                    Some(h) => _ = old[i].take().map(|c| h.insert(place(i), c)),
                    None => self.unsaved.entry(place(i)).or_insert((0, true)).1 = true,
                }
            }
        }
        done
    }
    fn world(&self) -> &dyn World {
        self
    }
    fn unlock(&mut self, at: [i32; 3]) -> Option<String> {
        let place = (at[0] >> 4, at[2] >> 4);
        let Some(Slot::Ready(c)) = self.columns.get_mut(&place) else { return None };
        let i = c.loot.iter().position(|l| l.0 == at)?;
        match &mut self.held {
            Some(h) => _ = h.entry(place).or_insert_with(|| c.clone()),
            None => self.unsaved.entry(place).or_insert((0, true)).1 = true,
        }
        let table = Arc::make_mut(c).loot.swap_remove(i).1;
        Some(table)
    }
}

/// As slow as the console is, for trying things out on a PC: how many times the work takes there.
#[cfg(not(target_os = "vita"))]
fn drag(begin: Instant) {
    if let Some(slow) = std::env::var("SLOW").ok().and_then(|s| s.parse::<f32>().ok()) {
        std::thread::sleep(begin.elapsed().mul_f32(slow - 1.0));
    }
}
#[cfg(target_os = "vita")]
fn drag(_: Instant) {}

/// Meshes, nothing else, so that a change never waits for the card.
fn work(shared: &Shared, send: &Sender<Done>) {
    let mut mesher = Mesher::default();
    let h = &shared.header;
    let patch = |mesher: &mut Mesher, at: At, mask: u64, around: &Around, fine: bool| {
        let start = Instant::now();
        let all = (0..h.sections as usize).filter(|sy| mask >> sy & 1 != 0).map(|sy| {
            let begin = Instant::now();
            let m = mesh(shared, mesher, at, around, sy, true, fine);
            drag(begin);
            (sy, m)
        });
        let all = all.collect();
        Done::Patch(at, all, start.elapsed().as_secs_f32())
    };
    // Between two sections there is time for what cannot wait. False when nobody listens any more.
    let aside = |mesher: &mut Mesher| {
        while let Some(Job::Patch(at, mask, around, fine)) = { shared.jobs.lock().unwrap().near.pop_front() } {
            if send.send(patch(mesher, at, mask, &around, fine)).is_err() {
                return false;
            }
        }
        true
    };
    loop {
        let job = {
            let mut jobs = shared.jobs.lock().unwrap();
            loop {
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
            Job::Regrade(at, around, fine) => {
                let mut all = Vec::new();
                for sy in 0..h.sections as usize {
                    if !aside(&mut mesher) {
                        return;
                    }
                    let begin = Instant::now();
                    all.push(mesh(shared, &mut mesher, at, &around, sy, false, fine));
                    drag(begin);
                }
                Done::Regrade(at, all)
            }
            Job::Patch(at, mask, around, fine) => patch(&mut mesher, at, mask, &around, fine),
            Job::Load(_) | Job::Save(..) | Job::Game(_) => continue,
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
        #[cfg(not(target_os = "vita"))]
        let writes = !matches!(job, Job::Load(_));
        let begin = Instant::now();
        let mut done = match job {
            Job::Load(at) => Done::Load(at, match store.and_then(|s| s.load(at.0, at.1, h, &mut tables)) {
                Some(mut c) => {
                    // The land's greens are the world file's to say: a new one may have others.
                    if let Ok(Some(fresh)) = format::read_column(&mut file, h, at.0, at.1) {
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
            Job::Save(at, c, changed) => Done::Save(Some(at), store.map_or(Ok(()), |s| if changed { s.save(&c) } else { s.keep(&c) })),
            Job::Game(text) => Done::Save(None, store.map_or(Ok(()), |s| s.save_game(&text))),
            _ => continue,
        };
        if let Done::Load(_, Ok(Some(c))) = &mut done {
            c.enliven(&shared.blocks.lives);
        }
        drag(begin);
        // What a small write takes on a memory card, roughly.
        #[cfg(not(target_os = "vita"))]
        if writes && std::env::var_os("SLOW").is_some() {
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
        if send.send(done).is_err() {
            return;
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
        let header = Header { sections: 4, min_x: -10, min_z: -10, size_x: 21, size_z: 21, states: vec![state("air", 0, 0), state("stone", 15, OPAQUE)], ..Default::default() };
        let mut floor = Section::new(0);
        floor.blocks.fill(1);
        let columns: Vec<Column> = (0..441).map(|i| Column { x: i % 21 - 10, z: i / 21 - 10, sections: vec![Some(floor.clone()), Some(Section::new(15)), None, None], ..Default::default() }).collect();
        let path = root.join("world.hvw");
        format::write(&mut File::create(&path).unwrap(), header.clone(), &columns).unwrap();
        let header = format::read_header(&mut File::open(&path).unwrap()).unwrap();
        let (blocks, models) = (Arc::new(Blocks::new(&header.states)), Arc::new(Models::new(header.states.clone(), 16, Vec::new())));
        let root = root.to_str().unwrap().to_string();
        let store = Store::open(&root, &header, blocks.clone()).unwrap();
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
        for i in 0..200 {
            assert!(s.set((i % 14 - 8) * 16 + 5, 20, (i / 14 - 8) * 16 + 5, 1));
        }
        assert!(s.set(9, 16, 9, 1));
        s.time(Instant::now(), [(0, 0)]);
        until(&mut s, |_, news| news.echo.is_some());
        assert!(s.stale.len() > 100, "{} columns were still to come", s.stale.len());
        until(&mut s, |s, _| s.settled((0, 0), 8));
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
        s.save_now();
        until(&mut s, |s, _| s.saved() && s.settled((0, 0), 8));
        let h = s.shared.header.clone();
        let kept = Store::open(&root, &h, s.blocks.clone()).unwrap().load(0, 0, &h, &mut Tables::new()).unwrap();
        let above = kept.sections[1].as_ref().unwrap();
        assert_eq!((above.blocks[index(3, 1, 3)], above.blocks[index(4, 1, 4)]), (1, 0));
    }
}
