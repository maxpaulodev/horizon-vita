//! Which tiles of far land there are around the land one can walk on, and where the one ends and the other begins. A tile
//! comes from the card or from the makers; what has been there block by block tells better how it looks, and is kept.
//! Beyond a distance one wide tile takes the place of four, never leaving a gap: the new ones wait until all are ready.
use crate::render::Renderer;
use crate::stream::{Afar, At, Map, Quick, Set, Stream, outside};
use horizon_vita_core::far::{self, Cell, Key, Looks, NOWHERE, REAL, SIDE};
use horizon_vita_core::format::{Column, S, index};
use horizon_vita_core::mesh::Models;
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;
use std::sync::Arc;

type Tiles<V> = HashMap<Key, V, BuildHasherDefault<Quick>>;
type Keys = HashSet<Key, BuildHasherDefault<Quick>>;
type Cells = Arc<Vec<Cell>>;

/// How far one can see, in chunks. 0: no farther than what is there block by block.
pub const DISTANCES: [i32; 6] = [0, 12, 16, 20, 24, 32];
/// The sizes of tiles in use: squares of four blocks, and of eight from so far on, if one sees that far at all.
const FINE: u8 = 1;
const WIDE: u8 = 2;
const PARTED: f32 = 256.0;
/// So much nearer than it came a tile has to be to be parted again.
const SLACK: f32 = 40.0;
/// Tiles are made ready so far beyond what is seen: what is not there when it comes into sight is missed.
const AHEAD: f32 = 72.0;
/// So far into the next column one has to go before all of this moves on, or walking along an edge would have the same
/// columns change back and forth.
const STICKS: f64 = 3.0;
/// Asked for at a time from the card, and given to be meshed.
const READS: usize = 4;
const MESHES: usize = 2;
/// So many new tiles are written at once.
const BATCH: usize = 24;
/// Blocks a guess may be too high by, and how far from real land such are put right.
const TREE: i16 = 12;
const RIGHTED: f32 = 112.0;
/// Blocks a second the haze draws back when far land is new. It does not come nearer again.
const OPENS: f32 = 60.0;

enum State {
    /// The card is being asked.
    Read,
    /// It is not there and has to be made.
    Absent,
    Made,
    Here,
}
struct Tile {
    state: State,
    cells: Cells,
    /// The columns of it, z first, that were taken from real ones.
    exact: u64,
    /// Whether the card does not have it so.
    fresh: bool,
    mesh: Option<Meshed>,
    /// Whether somebody makes a mesh of it now, and whether one is drawn.
    busy: bool,
    drawn: bool,
}

/// What a tile's mesh was made for.
#[derive(Clone, Copy, PartialEq)]
struct Meshed {
    /// The columns it leaves out, as they are there block by block.
    hidden: u64,
    /// The columns beside it that are, or are about to be: toward -x, -z, +z and +x, eight bits each.
    seams: u32,
    /// Whether real land is so near that it may change this tile's neighbours before this one is made anew.
    near: bool,
    /// Whether nobody knew how high it is on one of its sides.
    blind: bool,
    /// Whether something has changed since.
    old: bool,
}

/// A tile to be meshed: what is known of it and of those beside it, and the columns that tell better how it looks.
pub struct Work {
    key: Key,
    cells: Cells,
    beside: Vec<(Key, Cells)>,
    columns: Vec<(usize, Arc<Column>)>,
    hidden: u64,
    seams: u32,
    near: bool,
    blind: bool,
}
/// What came of it.
pub struct Worked {
    key: Key,
    /// The tile as those columns have changed it, and which they were.
    cells: Option<Cells>,
    exact: u64,
    hidden: u64,
    seams: u32,
    near: bool,
    blind: bool,
    mesh: far::Mesh,
}

impl Worked {
    pub fn key(&self) -> Key {
        self.key
    }
}

pub struct Far {
    /// The lowest block of the world.
    floor: i32,
    tiles: Tiles<Tile>,
    /// The tiles there should be, nearest first, with how far off they begin.
    wanted: Vec<(Key, f32)>,
    /// The same by the widest squares they lie in, and the tiles drawn in each of these.
    squares: Map<Vec<Key>>,
    shown: Map<Vec<Key>>,
    /// For which place, distances and so on that was found.
    order: (At, i32, i32),
    /// The columns that are there block by block.
    whole: Set,
    /// Whether there may be something to do.
    stirred: bool,
    /// Whether tiles wait for a maker, and whether some mesh is out of date.
    hungry: bool,
    old: bool,
    reading: usize,
    meshing: usize,
    /// Where the nearest land begins that is not to be seen yet.
    lack: f32,
    /// How far one sees now, in blocks.
    reach: f32,
    /// How often a column near by was there block by block and then only as far land again: never, if all is well.
    pub lost: usize,
}

/// Blocks from a point to a tile.
fn distance((level, x, z): Key, from: [f32; 2]) -> f32 {
    let size = far::span(level) as f32;
    let off = |lo: f32| lo.max(-lo - size).max(0.0);
    off(x as f32 * size - from[0]).hypot(off(z as f32 * size - from[1]))
}
fn root((level, x, z): Key) -> At {
    (x >> (WIDE - level), z >> (WIDE - level))
}
/// The bit of a tile's column.
fn bit(level: u8, at: At) -> u64 {
    let n = far::wide(level) as i32;
    1 << (at.1.rem_euclid(n) * n + at.0.rem_euclid(n))
}
fn columns((level, x, z): Key) -> impl Iterator<Item = At> {
    let n = far::wide(level) as i32;
    (0..n * n).map(move |i| (x * n + i % n, z * n + i / n))
}
pub fn pack(exact: u64, cells: &[Cell]) -> Vec<u8> {
    let mut out = exact.to_le_bytes().to_vec();
    cells.iter().for_each(|c| c.write(&mut out));
    out
}
pub fn unpack(bytes: &[u8]) -> Option<(u64, Cells)> {
    let (exact, rest) = bytes.split_first_chunk::<8>()?;
    let cells: Vec<Cell> = rest.chunks(Cell::BYTES).map(Cell::read).collect::<Option<_>>()?;
    (cells.len() == SIDE * SIDE).then(|| (u64::from_le_bytes(*exact), cells.into()))
}
/// Has the columns change the tile, then makes its mesh.
pub fn work(mut w: Work, models: &Models, looks: &Looks, floor: i32) -> Worked {
    let (level, tx, tz) = w.key;
    let (n, exact) = (16 / far::width(level) as usize, w.columns.iter().fold(0, |m, c| m | 1 << c.0));
    for (i, c) in &w.columns {
        let cells = Arc::make_mut(&mut w.cells);
        let (x, z) = (i % far::wide(level) * n, i / far::wide(level) * n);
        for (j, cell) in reduce(level, c, models, looks, floor).into_iter().enumerate() {
            cells[(z + j / n) * SIDE + x + j % n] = cell;
        }
    }
    let (size, wide) = (far::span(level), far::width(level));
    let height = |x: i32, z: i32| {
        w.beside.iter().find_map(|((level, tx, tz), cells)| {
            let (size, wide) = (far::span(*level), far::width(*level));
            let here = (x.div_euclid(size), z.div_euclid(size)) == (*tx, *tz);
            here.then(|| cells[(z.rem_euclid(size) / wide) as usize * SIDE + (x.rem_euclid(size) / wide) as usize].top)
        })
    };
    // How high it is beside each square of the edge: the lower of two places, as a finer tile may be there.
    let around = [(0, -1, 0), (1, 0, -1), (2, 0, 1), (3, 1, 0)].map(|(side, dx, dz)| {
        std::array::from_fn(|i| {
            if w.seams >> (side * 8 + i * wide as usize / 16) & 1 != 0 {
                return REAL;
            }
            let two = [1, 3].map(|q| {
                let along = i as i32 * wide + q * wide / 4;
                let edge = |d: i32| if d < 0 { -1 } else { size };
                let (x, z) = if dx != 0 { (edge(dx), along) } else { (along, edge(dz)) };
                height(tx * size + x, tz * size + z)
            });
            let beside = two.into_iter().flatten().min().unwrap_or(NOWHERE);
            if beside != NOWHERE && w.near {
                // Trees that were only guessed at may be gone there in the next frame.
                let own = w.cells[[i * SIDE, i, (SIDE - 1) * SIDE + i, i * SIDE + SIDE - 1][side]];
                return if beside < own.top { beside.min(own.top - TREE) } else { NOWHERE };
            }
            beside
        })
    });
    let mesh = far::mesh(w.key, &w.cells, w.hidden, &around);
    Worked { key: w.key, exact, hidden: w.hidden, seams: w.seams, near: w.near, blind: w.blind, mesh, cells: (exact != 0).then_some(w.cells) }
}

impl Far {
    pub fn new(floor: i32) -> Self {
        Self { floor, tiles: Tiles::default(), wanted: Vec::new(), squares: Map::default(), shown: Map::default(), order: ((0, 0), 0, 0), whole: Set::default(), stirred: true, hungry: false, old: false, reading: 0, meshing: 0, lack: 0.0, reach: 0.0, lost: 0 }
    }
    /// How far one sees, if that is farther than the real land goes.
    pub fn reach(&self) -> Option<f32> {
        (self.order.2 > self.order.1).then_some(self.reach)
    }
    /// Whether all that should be seen is.
    #[cfg(not(target_os = "vita"))]
    pub fn settled(&self) -> bool {
        self.order.2 <= self.order.1 || !self.stirred && self.reach.min(self.lack) >= (self.order.2 * 16) as f32 && !self.old && self.meshing == 0
    }
    #[cfg(not(target_os = "vita"))]
    pub fn stat(&self) -> String {
        let here = self.tiles.values().filter(|t| matches!(t.state, State::Here)).count();
        format!("far: {} tiles wanted, {here} here, {} drawn, nothing to be seen from {:.0} on", self.wanted.len(), self.shown.values().map(Vec::len).sum::<usize>(), self.lack)
    }

    /// The tiles of a square of the widest size.
    fn leaves(&self, at: At, from: [f32; 2], reach: f32) -> Vec<Key> {
        let whole = (WIDE, at.0, at.1);
        let off = distance(whole, from);
        if off > reach {
            return Vec::new();
        }
        let whole_now = self.shown.get(&at).is_some_and(|s| s.contains(&whole));
        if reach > PARTED + AHEAD + 64.0 && off > if whole_now { PARTED } else { PARTED + SLACK } {
            return vec![whole];
        }
        (0..4).map(|i| (FINE, at.0 * 2 + i % 2, at.1 * 2 + i / 2)).filter(|k| distance(*k, from) <= reach).collect()
    }
    fn plan(&mut self, center: At, chunks: i32) {
        let from = [center.0, center.1].map(|c| c as f32 * 16.0 + 8.0);
        let reach = (chunks * 16) as f32 + AHEAD;
        let n = far::wide(WIDE) as i32;
        let around = chunks / n + 2;
        let (cx, cz) = (center.0.div_euclid(n), center.1.div_euclid(n));
        self.wanted = (-around..=around).flat_map(|z| (-around..=around).map(move |x| (cx + x, cz + z))).flat_map(|at| self.leaves(at, from, reach)).map(|k| (k, distance(k, from))).collect();
        self.wanted.sort_by(|a, b| a.1.total_cmp(&b.1));
    }
    /// Notes in which of the widest squares the tiles lie.
    fn sort(&mut self) {
        self.squares.clear();
        for (key, _) in &self.wanted {
            self.squares.entry(root(*key)).or_default().push(*key);
            self.shown.entry(root(*key)).or_default();
        }
    }

    /// Brings all of it up to date, a little in each frame. `chunks`: how far to see. While the game is `loading` the
    /// card and the makers have better things to do.
    pub fn update(&mut self, [x, _, z]: [f64; 3], radius: i32, chunks: i32, stream: &mut Stream, render: &mut Renderer, dt: f32, loading: bool) {
        let chunks = if stream.makes() && render.sees_far() { chunks } else { 0 };
        for (key, news) in stream.take_far() {
            match news {
                Afar::Meshed(w) => self.take(w, render),
                news => self.arrive(key, news),
            }
        }
        let off = |c: i32, v: f64| (v - (c * 16 + 8) as f64).abs() > 8.0 + STICKS;
        let center = self.order.0;
        let center = if off(center.0, x) || off(center.1, z) { ((x / 16.0).floor() as i32, (z / 16.0).floor() as i32) } else { center };
        let moved = self.order != (center, radius, chunks);
        if moved {
            self.order = (center, radius, chunks);
            if chunks > radius {
                self.plan(center, chunks);
            } else {
                self.wanted.clear();
            }
            self.sort();
            self.stirred = true;
        }
        if std::mem::take(&mut render.arrived) || moved {
            self.whole = render.whole();
            self.border(center, radius, stream);
        }
        let (least, most) = ((radius * 16) as f32, (chunks.max(radius) * 16) as f32);
        if loading || chunks <= radius {
            self.reach = least;
            return self.clear(stream, render);
        }
        self.reach = (self.reach + OPENS * dt).clamp(least, most);
        if self.stirred || self.hungry && stream.far_room() {
            self.stirred = false;
            self.fetch(stream);
            self.show(stream, render);
            self.leave(stream);
        }
        while self.old && self.meshing < MESHES {
            self.mend(stream);
        }
    }

    /// Without far land there is only what was drawn to be let go.
    fn clear(&mut self, stream: &mut Stream, render: &mut Renderer) {
        if self.wanted.is_empty() && std::mem::take(&mut self.stirred) {
            self.show(stream, render);
            self.leave(stream);
        }
    }
    fn arrive(&mut self, key: Key, news: Afar) {
        self.stirred = true;
        self.reading -= matches!(news, Afar::Kept(..) | Afar::Absent) as usize;
        let Some(t) = self.tiles.get_mut(&key) else { return };
        match news {
            Afar::Kept(exact, cells) => (t.state, t.exact, t.cells) = (State::Here, exact, cells),
            Afar::Absent => t.state = State::Absent,
            Afar::Made(cells) if cells.len() == SIDE * SIDE => (t.state, t.cells, t.fresh) = (State::Here, cells.into(), true),
            // It could not be made: it is flat and low.
            _ => (t.state, t.cells) = (State::Here, vec![Cell { top: self.floor as i16, foot: self.floor as i16, ..Default::default() }; SIDE * SIDE].into()),
        }
        if matches!(t.state, State::Here) {
            self.touch(key, [false; 4]);
        }
    }
    /// Has the tiles beside one look again at how high it is: those on such sides of it, toward -x, -z, +z and +x, and of
    /// the others those that did not know.
    fn touch(&mut self, (level, x, z): Key, sides: [bool; 4]) {
        let size = far::span(level);
        let (lo, hi) = ([x * size, z * size], [(x + 1) * size, (z + 1) * size]);
        for (k, t) in &mut self.tiles {
            let own = far::span(k.0);
            let (a, b) = ([k.1 * own, k.2 * own], [(k.1 + 1) * own, (k.2 + 1) * own]);
            // It lies along a side of it, not only at a corner.
            let along = |i: usize| a[i] < hi[i] && b[i] > lo[i];
            let side = match () {
                _ if b[0] == lo[0] && along(1) => 0,
                _ if b[1] == lo[1] && along(0) => 1,
                _ if a[1] == hi[1] && along(0) => 2,
                _ if a[0] == hi[0] && along(1) => 3,
                _ => continue,
            };
            if let Some(m) = t.mesh.as_mut().filter(|m| m.blind || sides[side]) {
                (m.old, self.old) = (true, true);
            }
        }
    }
    /// Which columns of a tile are there block by block.
    fn hides(key: Key, center: At, radius: i32, whole: &Set) -> u64 {
        columns(key).filter(|at| outside((at.0 - center.0, at.1 - center.1), radius) == 0 && whole.contains(at)).fold(0, |m, at| m | bit(key.0, at))
    }
    /// Finds which tiles leave out columns that they should show now, or show some that are there.
    fn border(&mut self, center: At, radius: i32, stream: &Stream) {
        for (key, t) in &mut self.tiles {
            let Some(m) = &mut t.mesh else { continue };
            let near = Self::near(*key, center, radius);
            if !near && !m.near {
                continue;
            }
            let now = Self::hides(*key, center, radius, &self.whole);
            if near != m.near || now != m.hidden || Self::seams(*key, center, radius) != m.seams {
                // Whoever was there may have changed it.
                for at in columns(*key).filter(|at| m.hidden & !now & bit(key.0, *at) != 0 && stream.column(at.0, at.1).is_some()) {
                    t.exact &= !bit(key.0, at);
                }
                (m.old, self.old) = (true, true);
            }
        }
    }
    fn near(key: Key, center: At, radius: i32) -> bool {
        distance(key, [center.0, center.1].map(|c| c as f32 * 16.0 + 8.0)) < (radius * 16) as f32 + RIGHTED
    }
    /// Which columns along the edges of a tile are there block by block, or will be one step farther on.
    fn seams((level, x, z): Key, center: At, radius: i32) -> u32 {
        let n = far::wide(level) as i32;
        let (x, z) = (x * n - center.0, z * n - center.1);
        (0..4 * n).filter(|i| {
            let along = i % n;
            outside([(x - 1, z + along), (x + along, z - 1), (x + along, z + n), (x + n, z + along)][(i / n) as usize], radius) <= 1
        }).fold(0, |m, i| m | 1 << (i / n * 8 + i % n))
    }
    /// Asks for what is not here, nearest first.
    fn fetch(&mut self, stream: &mut Stream) {
        self.hungry = false;
        for (key, _) in &self.wanted {
            match self.tiles.get_mut(key).map(|t| &mut t.state) {
                None => {
                    let mut t = Tile { state: State::Read, cells: Cells::default(), exact: 0, fresh: false, mesh: None, busy: false, drawn: false };
                    // From the four that were there until now, if they are.
                    let four: [Key; 4] = std::array::from_fn(|i| (FINE, key.1 * 2 + i as i32 % 2, key.2 * 2 + i as i32 / 2));
                    let parts: Vec<&Tile> = four.iter().filter_map(|k| self.tiles.get(k)).filter(|t| matches!(t.state, State::Here)).collect();
                    if key.0 == WIDE && parts.len() == 4 {
                        t.cells = far::coarser(std::array::from_fn(|i| &**parts[i].cells)).into();
                        t.exact = four.iter().zip(&parts).flat_map(|(k, t)| columns(*k).filter(|at| t.exact & bit(FINE, *at) != 0)).fold(0, |m, at| m | bit(WIDE, at));
                        (t.state, t.fresh) = (State::Here, true);
                        self.stirred = true;
                    } else if self.reading < READS {
                        self.reading += 1;
                        stream.load_far(*key);
                    } else {
                        continue;
                    }
                    self.tiles.insert(*key, t);
                }
                Some(s @ State::Absent) => {
                    if self.hungry {
                        continue;
                    }
                    match stream.make_far(*key) {
                        true => *s = State::Made,
                        false => self.hungry = true,
                    }
                }
                _ => {}
            }
        }
    }
    /// Has what is here meshed and then drawn, and lets go of what that replaces.
    fn show(&mut self, stream: &mut Stream, render: &mut Renderer) {
        for i in 0..self.wanted.len() {
            let key = self.wanted[i].0;
            if self.meshing >= MESHES {
                break;
            }
            if self.tiles.get(&key).is_some_and(|t| matches!(t.state, State::Here) && t.mesh.is_none() && !t.busy) {
                self.mesh(key, stream);
            }
        }
        let (tiles, squares) = (&mut self.tiles, &self.squares);
        self.shown.retain(|at, shown| {
            let want = squares.get(at).map_or(&[][..], |v| v);
            let ready = |k: &Key| tiles.get(k).is_some_and(|t| t.mesh.is_some());
            // Mostly there is nothing to do.
            if shown.len() == want.len() && shown.iter().all(|k| want.contains(k)) {
                return !want.is_empty();
            }
            let gone: Vec<Key> = shown.iter().filter(|k| !want.contains(k)).copied().collect();
            let come: Vec<Key> = want.iter().filter(|k| !shown.contains(k) && ready(k)).copied().collect();
            // One of the other size stays until all that take its place are ready; what is only out of reach goes.
            let parted = gone.iter().any(|g| want.iter().any(|w| w.0 != g.0));
            if !parted || want.iter().all(ready) {
                if !gone.is_empty() || !come.is_empty() {
                    render.far_swap(&gone, &come);
                }
                for k in &gone {
                    _ = tiles.get_mut(k).map(|t| (t.mesh, t.drawn) = (None, false));
                }
                for k in &come {
                    _ = tiles.get_mut(k).map(|t| t.drawn = true);
                }
                shown.retain(|k| want.contains(k));
                shown.extend(come);
            }
            !want.is_empty() || !shown.is_empty()
        });
        // Where a tile of another size is drawn still there is something to be seen.
        let covered = |k: &Key| self.shown.get(&root(*k)).is_some_and(|s| s.iter().any(|s| s.0 != k.0));
        self.lack = self.wanted.iter().find(|w| tiles.get(&w.0).is_none_or(|t| !t.drawn) && !covered(&w.0)).map_or(f32::MAX, |w| w.1);
    }
    /// Has the nearest mesh made anew that is out of date.
    fn mend(&mut self, stream: &mut Stream) {
        let from = [self.order.0.0, self.order.0.1].map(|c| c as f32 * 16.0 + 8.0);
        let old = self.tiles.iter().filter(|t| !t.1.busy && t.1.mesh.is_some_and(|m| m.old)).map(|t| *t.0);
        match old.min_by(|a, b| distance(*a, from).total_cmp(&distance(*b, from))) {
            Some(key) => self.mesh(key, stream),
            None => self.old = false,
        }
    }
    fn mesh(&mut self, key: Key, stream: &mut Stream) {
        let (level, x, z) = key;
        let hidden = Self::hides(key, self.order.0, self.order.1, &self.whole);
        let here = |k: Key| self.tiles.get(&k).filter(|t| matches!(t.state, State::Here));
        // Of its own size first, else whatever lies there.
        let (mut beside, mut blind) = (Vec::with_capacity(4), false);
        for (dx, dz) in [(-1, 0), (0, -1), (0, 1), (1, 0)] {
            let next = (level, x + dx, z + dz);
            let had = beside.len();
            let mut look = |k: Key| beside.extend(here(k).map(|t| (k, t.cells.clone())));
            match here(next) {
                Some(_) => look(next),
                None if level == FINE => look((WIDE, next.1 >> 1, next.2 >> 1)),
                None => (0..4).for_each(|i| look((FINE, next.1 * 2 + i % 2, next.2 * 2 + i / 2))),
            }
            blind |= beside.len() == had;
        }
        let Some(t) = self.tiles.get_mut(&key) else { return };
        let known = hidden | t.exact;
        let columns = columns(key).enumerate().filter(|(i, _)| known >> i & 1 == 0).filter_map(|(i, at)| Some((i, stream.column(at.0, at.1)?.clone()))).collect();
        t.busy = true;
        if let Some(m) = &mut t.mesh {
            m.old = false;
        }
        self.meshing += 1;
        let (seams, near) = (Self::seams(key, self.order.0, self.order.1), Self::near(key, self.order.0, self.order.1));
        stream.mesh_far(Work { key, cells: t.cells.clone(), beside, columns, hidden, seams, near, blind });
    }
    /// Has a mesh drawn that was made, unless nobody wants it any more.
    fn take(&mut self, w: Worked, render: &mut Renderer) {
        self.meshing -= 1;
        self.stirred = true;
        let Some(t) = self.tiles.get_mut(&w.key) else { return };
        t.busy = false;
        let mut changed = [false; 4];
        if let Some(cells) = w.cells {
            for i in 0..SIDE {
                for (side, at) in [i * SIDE, i, (SIDE - 1) * SIDE + i, i * SIDE + SIDE - 1].into_iter().enumerate() {
                    changed[side] |= cells[at].top != t.cells[at].top;
                }
            }
            (t.cells, t.fresh) = (cells, true);
            t.exact |= w.exact;
        }
        let drawn = t.drawn;
        if let Some(m) = t.mesh.as_ref().filter(|_| drawn) {
            let (center, radius) = (self.order.0, self.order.1);
            self.lost += columns(w.key).filter(|at| m.hidden & !w.hidden & bit(w.key.0, *at) != 0 && outside((at.0 - center.0, at.1 - center.1), radius) == 0).count();
        }
        if drawn || self.wanted.iter().any(|k| k.0 == w.key) {
            render.far_put(w.key, &w.mesh, w.hidden, drawn);
            // It may have changed again meanwhile.
            let old = t.mesh.is_some_and(|m| m.old) || Self::hides(w.key, self.order.0, self.order.1, &self.whole) != w.hidden || Self::seams(w.key, self.order.0, self.order.1) != w.seams;
            self.old |= old;
            t.mesh = Some(Meshed { hidden: w.hidden, seams: w.seams, near: w.near, blind: w.blind, old });
        }
        if changed != [false; 4] {
            self.touch(w.key, changed);
        }
    }
    /// Lets go of tiles that nobody wants, and has new ones written now and then.
    fn leave(&mut self, stream: &mut Stream) {
        let wanted: Keys = self.wanted.iter().map(|w| w.0).collect();
        let going = |k: &Key, t: &Tile| t.mesh.is_none() && !t.busy && !wanted.contains(k) && matches!(t.state, State::Here | State::Absent);
        let gone: Vec<Key> = self.tiles.iter().filter(|(k, t)| going(k, t)).map(|t| *t.0).collect();
        let mut out = Vec::new();
        for k in gone {
            out.extend(self.tiles.remove(&k).filter(|t| t.fresh).map(|t| (k, t.exact, t.cells)));
        }
        if self.tiles.values().filter(|t| t.fresh).count() >= BATCH {
            out.extend(self.unkept());
        }
        if !out.is_empty() {
            stream.keep_far(out);
        }
    }
    fn unkept(&mut self) -> Vec<(Key, u64, Cells)> {
        self.tiles.iter_mut().filter(|t| t.1.fresh).map(|(k, t)| {
            t.fresh = false;
            (*k, t.exact, t.cells.clone())
        }).collect()
    }
    /// Has all of it written that the card does not have.
    pub fn save(&mut self, stream: &mut Stream) {
        let all = self.unkept();
        if !all.is_empty() {
            stream.keep_far(all);
        }
    }
}

fn reduce(level: u8, c: &Column, models: &Models, looks: &Looks, floor: i32) -> Vec<Cell> {
    let top = c.sections.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
    let block = |x: i32, y: i32, z: i32| {
        let y = (y - floor) as usize;
        c.sections.get(y / S).and_then(Option::as_ref).map_or(0, |s| s.blocks[index(x as usize, y % S, z as usize)])
    };
    far::reduce(level, models, looks, &c.tints, (floor, floor + (top * S) as i32), block)
}
