//! Loads and meshes columns on two worker threads, nearest first.
use horizon_vita_core::format::{self, Column, Header};
use horizon_vita_core::mesh::{Mesh, Mesher, Models, origin};
use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::BufReader;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

pub type At = (i32, i32);
type Around = [Option<Arc<Column>>; 9];

enum Job {
    Load(At),
    Mesh(At, Box<Around>),
}
enum Done {
    Load(At, std::io::Result<Option<Column>>),
    Mesh(At, Vec<Mesh>),
}
struct Shared {
    jobs: Mutex<VecDeque<Job>>,
    wake: Condvar,
    header: Arc<Header>,
    models: Arc<Models>,
}

enum Slot {
    Loading,
    /// Outside the world, or damaged.
    Missing,
    Ready(Arc<Column>),
}

pub struct Stream {
    shared: Arc<Shared>,
    done: Receiver<Done>,
    columns: HashMap<At, Slot>,
    /// Columns whose mesh was asked for.
    meshed: HashMap<At, bool>,
    waiting: usize,
    /// Offsets by distance, for the radius in `.0`.
    order: (i32, Vec<At>),
    pub errors: usize,
}

/// Jobs handed out at once: enough to keep both threads busy, few enough that turning round is noticed.
const IN_FLIGHT: usize = 6;
const THREADS: usize = 2;

impl Stream {
    pub fn new(path: &str, header: Arc<Header>, models: Arc<Models>) -> std::io::Result<Self> {
        let shared = Arc::new(Shared { jobs: Mutex::default(), wake: Condvar::new(), header, models });
        let (send, done) = channel();
        for i in 0..THREADS {
            let (shared, send, file) = (shared.clone(), send.clone(), File::open(path)?);
            std::thread::Builder::new().name(format!("stream {i}")).stack_size(256 << 10).spawn(move || {
                crate::platform::pin_worker(i);
                work(&shared, &send, file)
            })?;
        }
        Ok(Self { shared, done, columns: HashMap::new(), meshed: HashMap::new(), waiting: 0, order: (-1, Vec::new()), errors: 0 })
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
        self.waiting == 0 && (-radius..=radius).all(|z| (-radius..=radius).all(|x| self.settled_at((center.0 + x, center.1 + z))))
    }
    fn settled_at(&self, at: At) -> bool {
        matches!(self.columns.get(&at), Some(Slot::Missing)) || self.meshed.get(&at) == Some(&true)
    }

    /// Takes finished work and hands out more. Returns new meshes and the columns to forget.
    pub fn update(&mut self, center: At, radius: i32) -> (Vec<(At, Vec<Mesh>)>, Vec<At>) {
        let mut fresh = Vec::new();
        while let Ok(done) = self.done.try_recv() {
            self.waiting -= 1;
            match done {
                Done::Load(at, result) => {
                    let slot = match result {
                        Ok(Some(c)) => Slot::Ready(Arc::new(c)),
                        Ok(None) => Slot::Missing,
                        Err(e) => {
                            crate::platform::log(&format!("column {at:?}: {e}"));
                            self.errors += 1;
                            Slot::Missing
                        }
                    };
                    self.columns.insert(at, slot);
                }
                Done::Mesh(at, meshes) => {
                    if let Some(m) = self.meshed.get_mut(&at) {
                        *m = true;
                        fresh.push((at, meshes));
                    }
                }
            }
        }
        let far = |at: &At| (at.0 - center.0).abs().max((at.1 - center.1).abs());
        let gone: Vec<At> = self.meshed.keys().filter(|a| far(a) > radius + 1).copied().collect();
        for at in &gone {
            self.meshed.remove(at);
        }
        // A column still being read stays until it arrives.
        self.columns.retain(|at, s| far(at) <= radius + 2 || matches!(s, Slot::Loading));
        if self.order.0 != radius {
            let r = radius + 1;
            let mut all: Vec<At> = (-r..=r).flat_map(|z| (-r..=r).map(move |x| (x, z))).collect();
            all.sort_by_key(|a| a.0 * a.0 + a.1 * a.1);
            self.order = (radius, all);
        }
        let mut new = Vec::new();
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
                    let mut around: Around = Default::default();
                    let ready = around.iter_mut().enumerate().all(|(i, a)| {
                        match self.columns.get(&(at.0 + i as i32 % 3 - 1, at.1 + i as i32 / 3 - 1)) {
                            Some(Slot::Ready(c)) => *a = Some(c.clone()),
                            Some(Slot::Missing) => {}
                            _ => return false,
                        }
                        true
                    });
                    if ready {
                        self.meshed.insert(at, false);
                        new.push(Job::Mesh(at, Box::new(around)));
                    }
                }
                _ => {}
            }
        }
        if !new.is_empty() {
            self.waiting += new.len();
            self.shared.jobs.lock().unwrap().extend(new);
            self.shared.wake.notify_all();
        }
        (fresh, gone)
    }
}

fn work(shared: &Shared, send: &Sender<Done>, file: File) {
    let mut file = BufReader::with_capacity(64 << 10, file);
    let mut mesher = Mesher::default();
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
        let done = match job {
            Job::Load(at) => Done::Load(at, format::read_column(&mut file, &shared.header, at.0, at.1)),
            Job::Mesh(at, around) => Done::Mesh(at, mesh(shared, &mut mesher, at, &around)),
        };
        if send.send(done).is_err() {
            return;
        }
    }
}

fn mesh(shared: &Shared, mesher: &mut Mesher, at: At, around: &Around) -> Vec<Mesh> {
    let refs: [Option<&Column>; 9] = std::array::from_fn(|i| around[i].as_deref());
    let middle = refs[4].expect("the column being meshed");
    (0..middle.sections.len())
        .map(|sy| {
            if middle.sections[sy].is_none() {
                return Mesh::default();
            }
            mesher.padded.fill(&refs, sy, shared.models.edge);
            let corner = [at.0 * 16, (shared.header.min_section + sy as i32) * 16, at.1 * 16];
            mesher.build(&shared.models, corner.map(|b| b - origin(b)), &middle.tints)
        })
        .collect()
}
