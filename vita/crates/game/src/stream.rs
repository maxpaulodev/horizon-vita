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
    Patch(At, Vec<(usize, Mesh)>),
    Regrade(At, Vec<Mesh>),
    Save(Option<At>, std::io::Result<()>),
}
struct Shared {
    jobs: Mutex<VecDeque<Job>>,
    wake: Condvar,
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
    patching: Set,
    /// Sections that were held back and are now looked for.
    asked: Map<u64>,
    /// Changed or new columns, by how many updates ago and whether the player changed them, and those being written.
    unsaved: Map<(u32, bool)>,
    saving: Set,
    /// The player's side of the game to write next, and whether one is being written.
    game: Option<String>,
    writing: bool,
    waiting: usize,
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
        let shared = Arc::new(Shared { jobs: Mutex::default(), wake: Condvar::new(), header, models, blocks: blocks.clone(), store });
        let (send, done) = channel();
        for i in 0..THREADS {
            let (shared, send, file) = (shared.clone(), send.clone(), File::open(path)?);
            std::thread::Builder::new().name(format!("stream {i}")).stack_size(256 << 10).spawn(move || {
                crate::platform::pin_worker(i);
                work(&shared, &send, file)
            })?;
        }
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
            patching: Set::default(),
            asked: Map::default(),
            unsaved: Map::default(),
            saving: Set::default(),
            game: None,
            writing: false,
            waiting: 0,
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
        self.waiting == 0 && self.stale.is_empty() && self.asked.is_empty() && (-radius..=radius).all(|z| (-radius..=radius).all(|x| self.settled_at((center.0 + x, center.1 + z))))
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
    /// Has all changes written at the next update.
    pub fn save_now(&mut self) {
        self.unsaved.values_mut().for_each(|a| a.0 = REST);
    }

    /// Takes finished work and hands out more.
    pub fn update(&mut self, center: At, radius: i32) -> News {
        let mut news = News::default();
        while let Ok(done) = self.done.try_recv() {
            self.waiting -= 1;
            match done {
                Done::Load(at, result) => {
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
                Done::Patch(at, sections) => {
                    self.patching.remove(&at);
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
        self.make(center, radius);
        let mut urgent = Vec::new();
        let keep = radius + self.margin();
        for (at, (age, changed)) in &mut self.unsaved {
            *age += 1;
            if (*age > REST || far(at) > keep)
                && !self.saving.contains(at)
                && let Some(Slot::Ready(c)) = self.columns.get(at)
            {
                self.saving.insert(*at);
                urgent.push(Job::Save(*at, c.clone(), *changed));
            }
        }
        if !self.writing && let Some(text) = self.game.take() {
            self.writing = true;
            urgent.push(Job::Game(text));
        }
        for j in &urgent {
            if let Job::Save(at, ..) = j {
                self.unsaved.remove(at);
            }
        }
        // A column still being read stays until it arrives, a changed one until it is written.
        let (unsaved, saving) = (&self.unsaved, &self.saving);
        self.columns.retain(|at, s| far(at) <= keep || matches!(s, Slot::Loading) || unsaved.contains_key(at) || saving.contains(at));

        // Changes come before new land.
        self.stale.retain(|at, _| self.meshed.contains_key(at));
        let ready: Vec<At> = self.stale.keys().filter(|at| self.meshed.get(at) == Some(&true) && !self.patching.contains(at)).copied().collect();
        for at in ready {
            if let Some(around) = self.around(at) {
                let mask = self.stale.remove(&at).unwrap_or(0);
                self.patching.insert(at);
                urgent.push(Job::Patch(at, mask, around, !self.coarse.contains(&at)));
            }
        }

        if self.order.0 != radius {
            let r = radius + self.margin() - self.making.is_none() as i32;
            let mut all: Vec<At> = (-r..=r).flat_map(|z| (-r..=r).map(move |x| (x, z))).collect();
            all.sort_by_key(|a| a.0 * a.0 + a.1 * a.1);
            self.order = (radius, all);
        }
        let mut new = Vec::new();
        self.asked.retain(|at, _| self.meshed.contains_key(at));
        // One at a time for each column, or an older mesh could come last.
        let ready: Vec<At> = self.asked.keys().filter(|at| !self.patching.contains(at)).take(IN_FLIGHT.saturating_sub(self.waiting)).copied().collect();
        for at in ready {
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
                None => {
                    self.columns.insert(at, Slot::Loading);
                    new.push(Job::Load(at));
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
        if !new.is_empty() || !urgent.is_empty() {
            self.waiting += new.len() + urgent.len();
            let mut jobs = self.shared.jobs.lock().unwrap();
            jobs.extend(new);
            for j in urgent {
                jobs.push_front(j);
            }
            drop(jobs);
            self.shared.wake.notify_all();
        }
        news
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
                    if self.keep {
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
        let columns = std::array::from_fn(|i| {
            let slot = self.columns.get_mut(&place(i))?;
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
            }
            if area.changed[i] {
                self.unsaved.entry(place(i)).or_insert((0, true)).1 = true;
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
        let table = Arc::make_mut(c).loot.swap_remove(i).1;
        self.unsaved.entry(place).or_insert((0, true)).1 = true;
        Some(table)
    }
}

fn work(shared: &Shared, send: &Sender<Done>, file: File) {
    let mut file = BufReader::with_capacity(64 << 10, file);
    let mut mesher = Mesher::default();
    let mut tables = Tables::new();
    loop {
        let job = {
            let mut jobs = shared.jobs.lock().unwrap();
            loop {
                match jobs.pop_front() {
                    Some(j) => break j,
                    None => jobs = shared.wake.wait(jobs).unwrap(),
                }
            }
        };
        let h = &shared.header;
        let store = shared.store.as_ref();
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
            Job::Mesh(at, around, fine) => {
                let mut runs = Vec::new();
                let mut one = |sy: usize| {
                    let m = mesh(shared, &mut mesher, at, &around, sy, false, fine);
                    if around[4].as_ref().is_some_and(|c| c.sections.get(sy).is_some_and(Option::is_some)) {
                        let corner = [at.0 * 16, (h.min_section + sy as i32) * 16, at.1 * 16];
                        mesher.padded.runs(&shared.models, |p| runs.push(std::array::from_fn(|i| corner[i] + p[i])));
                    }
                    m
                };
                let all = (0..h.sections as usize).map(&mut one).collect();
                Done::Mesh(at, all, runs)
            }
            Job::Regrade(at, around, fine) => Done::Regrade(at, (0..h.sections as usize).map(|sy| mesh(shared, &mut mesher, at, &around, sy, false, fine)).collect()),
            Job::Patch(at, mask, around, fine) => Done::Patch(at, (0..h.sections as usize).filter(|sy| mask >> sy & 1 != 0).map(|sy| (sy, mesh(shared, &mut mesher, at, &around, sy, true, fine))).collect()),
            Job::Save(at, c, changed) => Done::Save(Some(at), store.map_or(Ok(()), |s| if changed { s.save(&c) } else { s.keep(&c) })),
            Job::Game(text) => Done::Save(None, store.map_or(Ok(()), |s| s.save_game(&text))),
        };
        if let Done::Load(_, Ok(Some(c))) = &mut done {
            c.enliven(&shared.blocks.lives);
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
