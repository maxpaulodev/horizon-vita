//! Land too far off to be there block by block: of each square of a few blocks only how high it is and the colours it
//! has from above and from the side. Sixteen by sixteen of these are a tile, which is one mesh. There are three sizes
//! of them, the wider the farther off. The colours are the means of the textures, as those have melted into one there.
use crate::format::{CUTOUT, FLUID, Tint};
use crate::mesh::{Models, Vertex, origin};
use crate::blocks::split;

/// Squares along a tile.
pub const SIDE: usize = 16;
pub const LEVELS: u8 = 3;
/// Blocks along a square, and along a tile.
pub fn width(level: u8) -> i32 {
    2 << level
}
pub fn span(level: u8) -> i32 {
    width(level) * SIDE as i32
}
/// A tile: its size, and where it is in tiles of that size.
pub type Key = (u8, i32, i32);
/// Columns along a tile.
pub fn wide(level: u8) -> usize {
    span(level) as usize / 16
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// The height one could stand at, and how far down what is on top reaches: leaves to where the trunks are seen, soil
    /// to the rock.
    pub top: i16,
    pub foot: i16,
    pub high: [u8; 3],
    pub side: [u8; 3],
    pub rock: [u8; 3],
}
impl Cell {
    /// Bytes of one on the card.
    pub const BYTES: usize = 13;
    pub fn write(&self, out: &mut Vec<u8>) {
        out.extend(self.top.to_le_bytes());
        out.extend(self.foot.to_le_bytes());
        [self.high, self.side, self.rock].iter().for_each(|c| out.extend(c));
    }
    pub fn read(b: &[u8]) -> Option<Self> {
        let b: &[u8; Self::BYTES] = b.try_into().ok()?;
        let color = |i: usize| [b[i], b[i + 1], b[i + 2]];
        Some(Self { top: i16::from_le_bytes([b[0], b[1]]), foot: i16::from_le_bytes([b[2], b[3]]), high: color(4), side: color(7), rock: color(10) })
    }
}

/// What a block is to one who looks from afar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    /// Nothing, or too thin to be seen.
    Slight,
    /// Snow and carpets, which lend the ground their colour.
    Cover,
    /// Leaves, trunks and the like, which stand on the ground.
    Crown,
    Water,
    Ground,
}
fn sort(name: &str, thin: bool, liquid: bool, bare: bool) -> Sort {
    let block = split(name).0;
    let ends = |all: &[&str]| all.iter().any(|e| block.ends_with(e));
    match block {
        "water" | "bubble_column" => Sort::Water,
        "snow" | "moss_carpet" | "pale_moss_carpet" => Sort::Cover,
        "bamboo" | "mushroom_stem" | "mangrove_roots" => Sort::Crown,
        "powder_snow" => Sort::Ground,
        "lily_pad" => Sort::Slight,
        _ if ends(&["_leaves", "_log", "_wood", "mushroom_block"]) => Sort::Crown,
        // Lava is as good as ground.
        _ if liquid => Sort::Ground,
        _ if bare || thin || ends(&["fence", "fence_gate", "_pane", "_bars", "_chain", "lantern", "rail", "carpet", "sign", "pointed_dripstone"]) => Sort::Slight,
        _ => Sort::Ground,
    }
}

/// The states of blocks as they are seen from afar.
pub struct Looks {
    sorts: Vec<Sort>,
    /// The mean colour of each tile of the atlas.
    means: Vec<[u8; 3]>,
}
/// So much of water's colour is its own: from afar one hardly sees into it.
const WATER: f32 = 0.94;
/// Leaves have dark gaps between them that a mean of the picture does not show.
const GAPS: f32 = 0.86;
/// How far down a tree's leaves go at most.
const CROWN: i32 = 5;
/// How deep soil goes.
const SOIL: i32 = 4;

impl Looks {
    /// `atlas`: its pixels, `cells` tiles of `cell` pixels along each edge.
    pub fn new(models: &Models, atlas: &[u8], cells: usize, cell: usize) -> Self {
        let sorts = models.states.iter().map(|s| sort(&s.name, s.boxes.is_empty(), s.is(FLUID) && s.quads.len() <= 6, s.quads.is_empty())).collect();
        let means = (0..cells * cells).map(|t| {
            let (mut sum, mut n) = ([0u32; 3], 0);
            for y in (t / cells * cell..).take(cell) {
                for p in atlas.get((y * cells * cell + t % cells * cell) * 4..).unwrap_or_default().as_chunks::<4>().0.iter().take(cell) {
                    (0..3).for_each(|i| sum[i] += p[i] as u32 * p[3] as u32);
                    n += p[3] as u32;
                }
            }
            sum.map(|s| s.checked_div(n).unwrap_or(0) as u8)
        }).collect();
        Self { sorts, means }
    }
    pub fn sort(&self, state: u16) -> Sort {
        self.sorts.get(state as usize).copied().unwrap_or(Sort::Slight)
    }
    /// The mean colour of a block's top or side.
    fn color(&self, m: &Models, state: u16, up: bool, tint: &Tint) -> [f32; 3] {
        let Some(s) = m.states.get(state as usize) else { return [128.0; 3] };
        let fits = |d: u8| if up { d == 1 } else { matches!(d, 2..=5) };
        let Some(q) = s.quads.iter().find(|q| fits(q.dir) && q.cull < 6).or(s.quads.iter().find(|q| fits(q.dir))).or(s.quads.first()) else { return [128.0; 3] };
        let (tile, hue) = m.hue(q, tint);
        let c = self.means.get(tile as usize).copied().unwrap_or([128; 3]);
        let gaps = if s.is(CUTOUT) { GAPS } else { 1.0 };
        std::array::from_fn(|i| c[i] as f32 * hue[i] as f32 / 255.0 * gaps)
    }
}
/// What stands where: a column of blocks, or what the generator says of one.
pub struct Place<'a> {
    pub tint: &'a Tint,
    pub models: &'a Models,
    pub looks: &'a Looks,
}
fn bytes(c: [f32; 3]) -> [u8; 3] {
    c.map(|v| v.round().clamp(0.0, 255.0) as u8)
}
fn mix(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] * k + b[i] * (1.0 - k))
}
impl Place<'_> {
    fn color(&self, state: u16, up: bool) -> [f32; 3] {
        self.looks.color(self.models, state, up, self.tint)
    }
    /// The square of a column whose highest block that is to be seen lies at `y`. `cover`: what lies on it, thin.
    /// `block` tells what is at a height, and `floor` is the lowest there is.
    pub fn cell(&self, y: i32, cover: Option<u16>, floor: i32, block: impl Fn(i32) -> u16) -> Cell {
        let sort = |y: i32| self.looks.sort(block(y));
        let top = block(y);
        // The side of the ground from a height on, without what may be in it.
        let rock = |from: i32| {
            let deep = block((from - SOIL - 2).max(floor));
            let of = if self.looks.sort(deep) == Sort::Ground { deep } else { block(from) };
            bytes(self.color(of, false))
        };
        match self.looks.sort(top) {
            Sort::Water => {
                let bed = (floor..y).rev().find(|&y| !matches!(sort(y), Sort::Water | Sort::Slight)).unwrap_or(floor);
                // Light gets fainter with each block of it.
                let dim = |l: f32| l / (4.0 - 3.0 * l);
                let light = dim((1.0 - (y - bed) as f32 / 15.0).max(0.0));
                let seen = self.color(block(bed), true).map(|c| c * (0.04 + light).min(1.0));
                let c = bytes(mix(self.color(top, true), seen, WATER));
                // Its side is seen only from under real water that ends there: the dark, down to the bed.
                Cell { top: y as i16 + 1, foot: bed as i16 + 1, high: c, side: bytes(seen), rock: rock(bed) }
            }
            Sort::Crown => {
                let ground = (floor..y).rev().find(|&y| matches!(sort(y), Sort::Ground | Sort::Water)).unwrap_or(floor);
                // Leaves end above the ground where the trees are tall; below them it is dark.
                let side = self.color(top, false);
                let under = mix(side, self.color(block(ground), false), 0.6).map(|c| c * 0.6);
                let foot = if y - ground > CROWN { y + 1 - CROWN } else { ground + 1 };
                Cell { top: y as i16 + 1, foot: foot as i16, high: bytes(self.color(cover.unwrap_or(top), true)), side: bytes(side), rock: bytes(under) }
            }
            _ => {
                // Turf, then earth.
                let under = block((y - 2).max(floor));
                let under = if self.looks.sort(under) == Sort::Ground { under } else { top };
                Cell { top: y as i16 + 1, foot: (y + 1 - SOIL).max(floor) as i16, high: bytes(self.color(cover.unwrap_or(top), true)), side: bytes(mix(self.color(top, false), self.color(under, false), 0.4)), rock: rock(y) }
            }
        }
    }
}

/// A real column as it is seen from afar: its part of a tile, z first. `tints` are those of four by four places,
/// `block` tells what is where in it, and `high` is above all of it.
pub fn reduce(level: u8, models: &Models, looks: &Looks, tints: &[Tint; 16], (floor, high): (i32, i32), block: impl Fn(i32, i32, i32) -> u16) -> Vec<Cell> {
    let w = width(level);
    let n = 16 / w;
    (0..n * n).map(|i| {
        let (cx, cz) = (i % n * w, i / n * w);
        let place = Place { tint: &tints[((cz + w / 2) / 4 * 4 + (cx + w / 2) / 4) as usize], models, looks };
        // Of four places in it the one that is second in height: what covers half of it counts.
        let mut four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| {
            let (x, z) = (cx + (2 * a + 1) * w / 4, cz + (2 * b + 1) * w / 4);
            let mut cover = None;
            let y = (floor..high).rev().find(|&y| match looks.sort(block(x, y, z)) {
                Sort::Slight => false,
                Sort::Cover => {
                    cover = Some(block(x, y, z));
                    false
                }
                _ => true,
            });
            (y.unwrap_or(floor), x, z, cover)
        });
        four.sort_by_key(|f| std::cmp::Reverse(f.0));
        let (y, x, z, cover) = four[1];
        place.cell(y, cover, floor, |y| block(x, y, z))
    }).collect()
}

/// A tile as triangles.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    /// Where the faces toward -x, -z, up, +z and +x start, in quads, then the end.
    pub starts: [u32; 6],
    /// The heights it lies between.
    pub low: i16,
    pub high: i16,
}
/// The full light of the sky and none of a lamp.
const LIGHT: i16 = 120 * 128;
/// All of it lies this much lower, in 1/32 block: as far as water does below a block's top, so that the two kinds of it
/// meet.
const LOWER: i16 = 4;
/// Faces that look up reach this much over each other, in 1/32 block: where three meet along one's edge, dots of what is
/// behind would shine through otherwise.
const LAP: i16 = 2;
/// How far a face goes down where nobody knows what is beside it.
const SKIRT: i16 = 12;
/// Where real blocks take over faces go down to the bottom of the world. On the way the light of the day goes out within so
/// many blocks: whoever looks out of a cave there sees the dark of it go on, and not the land from below.
const DUSK: i16 = 12;
const BOTTOM: i16 = -64;
/// A face from one height to another, its colour, the light at its upper and lower edge, and whether it only waits below
/// for what may change beside it, where not a dot of it is to shine through.
type Strip = (i16, i16, [u8; 3], [i16; 2], bool);
/// Unknown; and where the land is there block by block.
pub const NOWHERE: i16 = i16::MIN;
pub const REAL: i16 = i16::MIN + 1;

/// `hidden`: the columns of the tile, z first, that are there block by block. `around`: the heights of the squares
/// beyond the edges toward -x, -z, +z and +x.
pub fn mesh((level, tx, tz): Key, cells: &[Cell], hidden: u64, around: &[[i16; SIDE]; 4]) -> Mesh {
    let (w, n) = (width(level), SIDE as i32);
    let corner = [tx * span(level), tz * span(level)];
    let base = [origin(corner[0]), origin(0), origin(corner[1])];
    let per = SIDE / wide(level);
    let gone = |x: i32, z: i32| hidden >> (z as usize / per * wide(level) + x as usize / per) & 1 != 0;
    let cell = |x: i32, z: i32| &cells[(z * n + x) as usize];
    let mut out = Mesh { low: i16::MAX, high: i16::MIN, ..Default::default() };
    // Corners against the clock, seen from outside; x and z in squares, y in blocks.
    let push = |out: &mut Mesh, corners: [[i32; 3]; 4], color: [u8; 3], shade: f32, light: [i16; 2]| {
        let c = color.map(|v| (v as f32 * shade) as u8);
        for (i, [x, y, z]) in corners.into_iter().enumerate() {
            let at = [corner[0] + x * w - base[0], y - base[1], corner[1] + z * w - base[2]].map(|v| (v * 32) as i16);
            out.vertices.push(Vertex { pos: [at[0], at[1] - LOWER, at[2]], light: light[matches!(i, 1 | 2) as usize], uv: [0; 2], color: [c[0], c[1], c[2], 255] });
            (out.low, out.high) = (out.low.min(y as i16), out.high.max(y as i16));
        }
    };
    let sides = |out: &mut Mesh, dir: usize| {
        let (step, shade) = [((-1, 0), 0.6), ((0, -1), 0.8), ((0, 1), 0.8), ((1, 0), 0.6)][dir];
        for row in 0..n {
            // What still goes on, and since where.
            let mut open: [Option<(i32, Strip)>; 3] = [None; 3];
            for i in 0..=n {
                let mut parts: [Option<Strip>; 3] = [None; 3];
                let (x, z) = if step.0 != 0 { (row, i) } else { (i, row) };
                if i < n && !gone(x, z) {
                    let (c, (bx, bz)) = (cell(x, z), (x + step.0, z + step.1));
                    let beside = match () {
                        _ if bx < 0 || bz < 0 || bx >= n || bz >= n => around[dir][i as usize],
                        _ if gone(bx, bz) => REAL,
                        _ => cell(bx, bz).top,
                    };
                    let sunk = beside == NOWHERE;
                    let down = match beside {
                        NOWHERE => c.top - SKIRT,
                        REAL => BOTTOM.min(c.top),
                        h => h,
                    };
                    let middle = c.foot.clamp(down.min(c.top), c.top);
                    let dusk = if beside == REAL { (middle - DUSK).max(down) } else { middle };
                    let strip = |lo: i16, hi: i16, color, light, sunk| (lo < hi).then_some((lo, hi, color, light, sunk));
                    parts = [
                        strip(middle, c.top, c.side, [LIGHT; 2], sunk),
                        strip(dusk, middle, c.rock, [LIGHT, 0], false),
                        strip(down, dusk, c.rock, if beside == REAL { [0; 2] } else { [LIGHT; 2] }, sunk && middle == c.top),
                    ];
                }
                for (open, part) in open.iter_mut().zip(parts) {
                    if let Some((from, strip)) = *open {
                        if part == Some(strip) {
                            continue;
                        }
                        let (lo, hi, color, light, sunk) = strip;
                        let (lo, hi) = (lo as i32, hi as i32);
                        // The plane the faces lie in, and the way along it.
                        let plane = row + (step.0 + step.1 > 0) as i32;
                        let at = |along: i32, y: i32| if step.0 != 0 { [plane, y, along] } else { [along, y, plane] };
                        let (a, b) = if matches!(dir, 0 | 2) { (from, i) } else { (i, from) };
                        push(out, [at(a, hi), at(a, lo), at(b, lo), at(b, hi)], color, shade, light);
                        if sunk {
                            let first = out.vertices.len() - 4;
                            [0, 3].iter().for_each(|i| out.vertices[first + i].pos[1] -= LAP);
                        }
                    }
                    *open = part.map(|p| (i, p));
                }
            }
        }
    };
    sides(&mut out, 0);
    out.starts[1] = out.vertices.len() as u32 / 4;
    sides(&mut out, 1);
    out.starts[2] = out.vertices.len() as u32 / 4;
    let mut taken = [false; SIDE * SIDE];
    for z in 0..n {
        for x in 0..n {
            let me = cell(x, z);
            let fits = |x: i32, z: i32, taken: &[bool]| x < n && z < n && !taken[(z * n + x) as usize] && !gone(x, z) && (cell(x, z).top, cell(x, z).high) == (me.top, me.high);
            if !fits(x, z, &taken) {
                continue;
            }
            let along = (x..=n).find(|&x| !fits(x, z, &taken)).unwrap_or(n);
            let down = (z..=n).find(|&z| (x..along).any(|x| !fits(x, z, &taken))).unwrap_or(n);
            for z in z..down {
                taken[(z * n + x) as usize..(z * n + along) as usize].fill(true);
            }
            let y = me.top as i32;
            let from = out.vertices.len();
            push(&mut out, [[x, y, z], [x, y, down], [along, y, down], [along, y, z]], me.high, 1.0, [LIGHT; 2]);
            for (v, (dx, dz)) in out.vertices[from..].iter_mut().zip([(-1, -1), (-1, 1), (1, 1), (1, -1)]) {
                (v.pos[0], v.pos[2]) = (v.pos[0] + dx * LAP, v.pos[2] + dz * LAP);
            }
        }
    }
    out.starts[3] = out.vertices.len() as u32 / 4;
    sides(&mut out, 2);
    out.starts[4] = out.vertices.len() as u32 / 4;
    sides(&mut out, 3);
    out.starts[5] = out.vertices.len() as u32 / 4;
    out
}
/// One tile from the four of half its size: of each four squares the one that is second in height.
pub fn coarser(four: [&[Cell]; 4]) -> Vec<Cell> {
    let half = SIDE / 2;
    (0..SIDE * SIDE).map(|i| {
        let (x, z) = (i % SIDE, i / SIDE);
        let from = four[z / half * 2 + x / half];
        let (x, z) = (x % half * 2, z % half * 2);
        let mut all = [0, 1, SIDE, SIDE + 1].map(|o| from[z * SIDE + x + o]);
        all.sort_by_key(|c| std::cmp::Reverse(c.top));
        all[1]
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVEN: [[i16; SIDE]; 4] = [[10; SIDE]; 4];
    fn flat() -> Vec<Cell> {
        vec![Cell { top: 10, foot: 6, high: [1, 2, 3], side: [4, 5, 6], rock: [7, 8, 9] }; SIDE * SIDE]
    }
    /// The blocks a quad covers, from its lowest corner to its highest, and which way it looks.
    fn quads(m: &Mesh, group: usize) -> Vec<([f32; 3], [f32; 3], [i32; 3])> {
        (m.starts[group]..m.starts[group + 1]).map(|q| {
            let v = &m.vertices[q as usize * 4..][..4];
            let p = |i: usize| -> [f32; 3] { std::array::from_fn(|k| (v[i].pos[k] + if k == 1 { LOWER } else { 0 }) as f32 / 32.0 + 256.0) };
            let (a, b): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| p(1)[k] - p(0)[k]), std::array::from_fn(|k| p(2)[k] - p(0)[k]));
            let look = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]].map(|v| if v == 0.0 { 0 } else { v.signum() as i32 });
            let lap = |k: usize| if group == 2 && k != 1 { LAP as f32 / 32.0 } else { 0.0 };
            (std::array::from_fn(|k| (0..4).map(|i| p(i)[k]).fold(f32::MAX, f32::min) + lap(k)), std::array::from_fn(|k| (0..4).map(|i| p(i)[k]).fold(f32::MIN, f32::max) - lap(k)), look)
        }).collect()
    }

    #[test]
    fn flat_land_is_one_face_that_looks_up() {
        let m = mesh((1, 0, 0), &flat(), 0, &EVEN);
        assert_eq!(quads(&m, 2), [([0.0, 10.0, 0.0], [64.0, 10.0, 64.0], [0, 1, 0])]);
        assert_eq!(m.vertices.len(), 4);
    }
    #[test]
    fn a_step_has_its_side_toward_the_lower_land() {
        let mut cells = flat();
        cells[5 * SIDE + 3] = Cell { top: 20, foot: 16, ..cells[0] };
        let m = mesh((1, 0, 0), &cells, 0, &EVEN);
        // Of two colours, soil over rock, on each of the four sides; the square is at 12 to 16 and 20 to 24.
        for (group, look, lo, hi) in [(0, [-1, 0, 0], [12.0, 20.0], [12.0, 24.0]), (1, [0, 0, -1], [12.0, 20.0], [16.0, 20.0]), (3, [0, 0, 1], [12.0, 24.0], [16.0, 24.0]), (4, [1, 0, 0], [16.0, 20.0], [16.0, 24.0])] {
            let all = quads(&m, group);
            assert_eq!(all, [([lo[0], 16.0, lo[1]], [hi[0], 20.0, hi[1]], look), ([lo[0], 10.0, lo[1]], [hi[0], 16.0, hi[1]], look)]);
        }
    }
    #[test]
    fn what_is_there_block_by_block_is_left_out_and_nobody_sees_under_the_rest() {
        // The second column of sixteen, at 16 to 32 along x.
        let m = mesh((1, 0, 0), &flat(), 1 << 1, &EVEN);
        let area: f32 = quads(&m, 2).iter().map(|q| (q.1[0] - q.0[0]) * (q.1[2] - q.0[2])).sum();
        assert_eq!(area, 64.0 * 64.0 - 256.0);
        // The land before it, behind it and beside it ends in faces that go down to the bottom of the world.
        for (group, at) in [(4, [16.0, 0.0, 16.0, 16.0]), (0, [32.0, 0.0, 32.0, 16.0]), (1, [16.0, 16.0, 32.0, 16.0])] {
            let all = quads(&m, group);
            assert!(all.iter().all(|(a, b, _)| [a[0], a[2], b[0], b[2]] == at), "{all:?}");
            assert_eq!(all.iter().map(|q| q.0[1]).fold(f32::MAX, f32::min), BOTTOM as f32);
            // In the dark, where one could see it from below.
            let low = (m.starts[group]..m.starts[group + 1]).flat_map(|q| &m.vertices[q as usize * 4..][..4]).filter(|v| v.pos[1] < (-7 - 256) * 32);
            assert!(low.clone().count() > 0 && low.clone().all(|v| v.light == 0));
        }
        // Where nobody knows what comes next it goes on a little.
        let mut around = EVEN;
        around[0] = [NOWHERE; SIDE];
        let m = mesh((1, 0, 0), &flat(), 0, &around);
        assert_eq!(quads(&m, 0).iter().map(|q| q.0[1]).fold(f32::MAX, f32::min), (10 - SKIRT) as f32);
    }
    #[test]
    fn four_tiles_make_a_wider_one_in_their_places() {
        let tile = |n: i16| (0..SIDE * SIDE).map(|i| Cell { top: n * 1000 + i as i16, ..Default::default() }).collect::<Vec<_>>();
        let all = [tile(0), tile(1), tile(2), tile(3)];
        let one = coarser(std::array::from_fn(|i| &all[i][..]));
        // The second highest of squares 0, 1, 16 and 17 of the first; and the same at the end of the last.
        assert_eq!((one[0].top, one[8].top, one[8 * SIDE].top, one[255].top), (16, 1016, 2016, 3000 + 254));
    }
    #[test]
    fn a_square_comes_back_from_the_card_as_it_was() {
        let c = Cell { top: -7, foot: 300, high: [1, 2, 3], side: [4, 5, 6], rock: [7, 8, 9] };
        let mut out = Vec::new();
        c.write(&mut out);
        assert_eq!((out.len(), Cell::read(&out)), (Cell::BYTES, Some(c)));
    }
}
