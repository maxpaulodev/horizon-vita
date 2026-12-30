//! What became of the land, kept beside the world it belongs to, and the player's side of the game. Columns lie sixteen
//! by sixteen in a file, new ones always at its end: those as they were made in one, those that changed in another.
//! What the player changed goes to the card when they say so; until then it waits here, packed. The rest of the land
//! goes there by itself, many columns at once, as making it anew takes longer.
use horizon_vita_core::format::{self, Column, Header};
use horizon_vita_core::blocks::{Blocks, split};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::{Arc, Mutex};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 4] = b"HVE1";

pub fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// What became of a column since it was made or read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Nothing: it is new.
    Made,
    /// Water ran or grass grew, away from the player. That would happen again by itself.
    Grown,
    /// Something changed where the player was.
    Mine,
}

pub struct Store {
    folder: PathBuf,
    /// Tells apart lists of block states: a new version of the world file may number its blocks anew.
    table: u64,
    blocks: Arc<Blocks>,
    card: Mutex<Card>,
}
type Place = (i32, i32);
/// What is where on the card, so that no file is ever looked for in vain, and what is not there yet.
#[derive(Default)]
struct Card {
    /// The files of columns there are, and what those looked into so far hold.
    files: HashSet<(bool, Place)>,
    regions: HashMap<(bool, Place), Region>,
    /// Columns that versions before 0.8.2 wrote to a file each.
    single: HashSet<Place>,
    /// Files read lately, still open.
    open: Vec<((bool, Place), File)>,
    /// Columns packed and not written.
    shelf: HashMap<Place, (Kind, Vec<u8>)>,
    /// Bytes of them: the land's own, and the player's.
    waiting: [usize; 2],
}
#[derive(Default)]
struct Region {
    /// Where each column's bytes are and how many.
    columns: HashMap<Place, (u64, u32)>,
    /// The end of what is whole.
    end: u64,
    /// Bytes of columns that were written again since.
    dead: u64,
}
/// Before each column in a file: its place, length and sum.
const RECORD: usize = 20;
/// Files kept open for reading.
const OPEN: usize = 6;
/// The land's own columns go to the card when this much of them waits and nothing else is to be done, or this much.
const BATCH: [usize; 2] = [512 << 10, 2 << 20];
/// So much of the player's own is written even unasked: memory is short.
const FULL: usize = 8 << 20;
/// A file with more than this in vain, and more of that than not, is written anew.
const WASTE: u64 = 256 << 10;

/// Old numbers to new ones, for a table other than this world's.
pub type Tables = HashMap<u64, Option<Vec<u16>>>;

fn region_of(at: Place) -> Place {
    (at.0 >> 4, at.1 >> 4)
}

impl Store {
    /// The folder of the land a world file comes with.
    pub fn given(h: &Header) -> String {
        let mut place = Vec::new();
        if let Some(seed) = h.seed {
            // The same land however much of it the file holds.
            place.extend(b"seed");
            place.extend(seed.to_le_bytes());
        } else {
            for v in [h.min_section, h.sections as i32, h.min_x, h.min_z, h.size_x as i32, h.size_z as i32] {
                place.extend(v.to_le_bytes());
            }
            h.spawn.iter().for_each(|v| place.extend(v.to_bits().to_le_bytes()));
        }
        format!("{:016x}", hash(&place))
    }
    pub fn open(root: &str, id: &str, h: &Header, blocks: Arc<Blocks>) -> io::Result<Self> {
        let saves = Path::new(root).join("saves");
        let folder = saves.join(id);
        // One level at a time, whatever the system calls a folder that is there already.
        for f in [Path::new(root), &saves, &folder] {
            if let Err(e) = std::fs::create_dir(f)
                && !f.is_dir()
            {
                return Err(e);
            }
        }
        let list = h.states.iter().map(|s| &*s.name).collect::<Vec<_>>().join("\n");
        let table = hash(list.as_bytes());
        let file = folder.join(format!("blocks-{table:016x}.txt"));
        if read(&file).is_none() {
            write(&file, &sealed(list.as_bytes()))?;
        }
        let mut card = Card::default();
        for name in std::fs::read_dir(&folder)?.flatten().map(|f| f.file_name().to_string_lossy().into_owned()) {
            let mut parts = name.trim_end_matches(".new").split('.');
            let (what, x, z) = (parts.next(), parts.next().and_then(|v| v.parse().ok()), parts.next().and_then(|v| v.parse().ok()));
            if let (Some(what), Some(x), Some(z)) = (what, x, z) {
                match what {
                    "c" => _ = card.single.insert((x, z)),
                    "l" | "s" => _ = card.files.insert((what == "s", (x, z))),
                    _ => {}
                }
            }
        }
        Ok(Self { folder, table, blocks, card: Mutex::new(card) })
    }
    fn single(&self, (x, z): Place) -> PathBuf {
        self.folder.join(format!("c.{x}.{z}"))
    }
    fn file(&self, (changed, (x, z)): (bool, Place)) -> PathBuf {
        self.folder.join(format!("{}.{x}.{z}", if changed { 's' } else { 'l' }))
    }

    /// Packs a column and keeps it until it is written.
    pub fn put(&self, c: &Column, kind: Kind) {
        let mut body = self.table.to_le_bytes().to_vec();
        body.extend(format::encode_column(c));
        body.shrink_to_fit();
        self.card.lock().unwrap().shelve((c.x, c.z), kind, body);
    }
    /// Writes the land's own columns if it is time to: `idle` when nothing else is to be done. Whether it did.
    pub fn tidy(&self, idle: bool) -> io::Result<bool> {
        let card = &mut *self.card.lock().unwrap();
        if card.waiting[1] > FULL {
            crate::platform::log("too much is unsaved: what changed in the land is written now");
            return self.write_out(card, true).map(|_| true);
        }
        if card.waiting[0] > BATCH[!idle as usize] { self.write_out(card, false).map(|_| true) } else { Ok(false) }
    }
    /// Writes everything, the player's side of the game last.
    pub fn save(&self, game: &str) -> io::Result<()> {
        self.write_out(&mut self.card.lock().unwrap(), true)?;
        write(&self.folder.join("game.txt"), game.as_bytes())
    }
    fn write_out(&self, card: &mut Card, mine: bool) -> io::Result<()> {
        let mut by: HashMap<(bool, Place), Vec<Place>> = HashMap::new();
        for (&at, (kind, _)) in card.shelf.iter().filter(|(_, c)| mine || c.0 != Kind::Mine) {
            by.entry((*kind != Kind::Made, region_of(at))).or_default().push(at);
        }
        for (key, mut places) in by {
            places.sort_unstable();
            // Only what is on the card leaves the shelf.
            self.append(card, key, &places)?;
            for at in places {
                card.unshelve(at);
                if card.single.remove(&at) {
                    let old = self.single(at);
                    crate::platform::card(15.0, 0);
                    [&old, &with_new(&old)].into_iter().for_each(|f| _ = std::fs::remove_file(f));
                }
            }
        }
        Ok(())
    }
    /// Puts packed columns at the end of their file, all at once.
    fn append(&self, card: &mut Card, key: (bool, Place), places: &[Place]) -> io::Result<()> {
        self.region(card, key);
        let path = self.file(key);
        card.open.retain(|o| o.0 != key);
        let (shelf, Some(region)) = (&card.shelf, card.regions.get_mut(&key)) else { return Ok(()) };
        let (mut out, mut news) = (Vec::new(), Vec::new());
        for at in places {
            let Some((_, body)) = shelf.get(at) else { continue };
            // Made twice, it came out the same.
            if !key.0 && region.columns.contains_key(at) {
                continue;
            }
            out.extend(at.0.to_le_bytes());
            out.extend(at.1.to_le_bytes());
            out.extend((body.len() as u32).to_le_bytes());
            out.extend(hash(body).to_le_bytes());
            news.push((*at, (region.end + out.len() as u64, body.len() as u32)));
            out.extend(body);
        }
        crate::platform::card(12.0, out.len());
        let mut file = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(&path)?;
        // Over anything that was cut short.
        file.seek(SeekFrom::Start(region.end))?;
        file.write_all(&out)?;
        drop(file);
        region.end += out.len() as u64;
        for (at, place) in news {
            region.dead += region.columns.insert(at, place).map_or(0, |old| old.1 as u64 + RECORD as u64);
        }
        card.files.insert(key);
        if region.dead > WASTE && region.dead * 2 > region.end {
            // What is there stays good if this fails.
            if let Err(e) = self.renew(card, key) {
                crate::platform::log(&format!("{} keeps what is old: {e}", path.display()));
            }
        }
        Ok(())
    }
    /// Writes a file anew without what was written again since.
    fn renew(&self, card: &mut Card, key: (bool, Place)) -> io::Result<()> {
        let Some(region) = card.regions.get(&key) else { return Ok(()) };
        let path = self.file(key);
        let mut file = File::open(&path)?;
        let mut places: Vec<_> = region.columns.iter().map(|(at, p)| (*at, *p)).collect();
        places.sort_unstable_by_key(|p| p.1.0);
        let (mut out, mut fresh) = (Vec::new(), Region::default());
        for (at, (from, len)) in places {
            let start = out.len();
            out.resize(start + RECORD + len as usize, 0);
            file.seek(SeekFrom::Start(from - RECORD as u64))?;
            file.read_exact(&mut out[start..])?;
            fresh.columns.insert(at, ((start + RECORD) as u64, len));
        }
        drop(file);
        fresh.end = out.len() as u64;
        write(&path, &out)?;
        card.regions.insert(key, fresh);
        Ok(())
    }
    /// Has a file looked into, if there is one, for what it holds.
    fn region<'a>(&self, card: &'a mut Card, key: (bool, Place)) -> &'a mut Region {
        let there = card.files.contains(&key);
        card.regions.entry(key).or_insert_with(|| {
            let mut r = Region::default();
            if !there {
                return r;
            }
            crate::platform::card(8.0, 0);
            // The power went while it was written anew.
            let path = self.file(key);
            let Ok(mut file) = File::open(&path).or_else(|_| std::fs::rename(with_new(&path), &path).and_then(|_| File::open(&path))) else { return r };
            let size = file.metadata().map_or(0, |m| m.len());
            let mut head = [0; RECORD];
            while file.seek(SeekFrom::Start(r.end)).is_ok() && file.read_exact(&mut head).is_ok() {
                crate::platform::card(0.5, 0);
                let word = |i: usize| u32::from_le_bytes(head[i..i + 4].try_into().unwrap());
                let (place, len) = ((word(0) as i32, word(4) as i32), word(8));
                let next = r.end + RECORD as u64 + len as u64;
                if next > size || region_of(place) != key.1 {
                    break;
                }
                r.dead += r.columns.insert(place, (r.end + RECORD as u64, len)).map_or(0, |old| old.1 as u64 + RECORD as u64);
                r.end = next;
            }
            r
        })
    }
    fn kept(&self, card: &mut Card, changed: bool, at: Place) -> Option<Vec<u8>> {
        let key = (changed, region_of(at));
        let &(from, len) = self.region(card, key).columns.get(&at)?;
        // A file that was open while the console slept may be lost: once more, then, from the start.
        for _ in 0..2 {
            let mut file = match card.open.iter().position(|o| o.0 == key) {
                Some(i) => card.open.remove(i).1,
                None => {
                    crate::platform::card(8.0, 0);
                    match File::open(self.file(key)) {
                        Ok(f) => f,
                        Err(_) => continue,
                    }
                }
            };
            crate::platform::card(1.0, len as usize);
            let mut bytes = vec![0; len as usize + 8];
            if file.seek(SeekFrom::Start(from - 8)).and_then(|_| file.read_exact(&mut bytes)).is_err() {
                continue;
            }
            card.open.truncate(OPEN - 1);
            card.open.insert(0, (key, file));
            let (sum, body) = bytes.split_at(8);
            if hash(body).to_le_bytes() == sum {
                return Some(body.to_vec());
            }
            break;
        }
        // Damaged: it is made and written again.
        self.region(card, key).columns.remove(&at);
        None
    }
    /// The column as it was left, or as it was made here before, and whether the world file is to be asked for what
    /// this one does not know or has from an older one.
    pub fn load(&self, x: i32, z: i32, h: &Header, tables: &mut Tables) -> Option<(Column, bool)> {
        let at = (x, z);
        let card = &mut *self.card.lock().unwrap();
        let mut body = card.shelf.get(&at).map(|c| c.1.clone()).or_else(|| self.kept(card, true, at));
        if body.is_none() && card.single.contains(&at) {
            body = read(&self.single(at));
        }
        if let Some(c) = body.and_then(|b| self.unpack(&b, x, z, h, tables)) {
            return Some(c);
        }
        h.seed?;
        // Land as 0.6 made it does not know its biomes: it is made again, the same as it was.
        let made = self.kept(card, false, at)?;
        let made = self.unpack(&made, x, z, h, tables).filter(|c| c.0.biomes.is_some());
        if made.is_none() {
            self.region(card, (false, region_of(at))).columns.remove(&at);
        }
        made
    }
    fn unpack(&self, body: &[u8], x: i32, z: i32, h: &Header, tables: &mut Tables) -> Option<(Column, bool)> {
        let (table, packed) = body.split_at_checked(8)?;
        let table = u64::from_le_bytes(table.try_into().ok()?);
        if table == self.table {
            let c = format::decode_column(packed, x, z, h.sections as usize, h.states.len()).ok()?;
            let old = c.biomes.is_none();
            return Some((c, old));
        }
        let map = tables.entry(table).or_insert_with(|| {
            let list = read(&self.folder.join(format!("blocks-{table:016x}.txt")))?;
            // A state this world does not have becomes the block's most ordinary one.
            let find = |n: &str| self.blocks.state(n).or_else(|| self.blocks.item(split(n).0)).unwrap_or(0);
            Some(String::from_utf8_lossy(&list).split('\n').map(find).collect())
        });
        let map = map.as_ref()?;
        let mut c = format::decode_column(packed, x, z, h.sections as usize, map.len()).ok()?;
        c.sections.iter_mut().flatten().flat_map(|s| s.blocks.iter_mut()).for_each(|b| *b = map[*b as usize]);
        Some((c, true))
    }
    pub fn load_game(&self) -> Vec<String> {
        ["game.txt", "game.txt.new"].iter().filter_map(|n| std::fs::read_to_string(self.folder.join(n)).ok()).collect()
    }
}
impl Card {
    fn shelve(&mut self, at: Place, kind: Kind, body: Vec<u8>) {
        let kind = self.unshelve(at).map_or(kind, |old| old.max(kind));
        self.waiting[(kind == Kind::Mine) as usize] += body.len();
        self.shelf.insert(at, (kind, body));
    }
    fn unshelve(&mut self, at: Place) -> Option<Kind> {
        let (kind, body) = self.shelf.remove(&at)?;
        self.waiting[(kind == Kind::Mine) as usize] -= body.len();
        Some(kind)
    }
}

/// The bytes with their sum before them, so that a file cut short is known for one.
fn sealed(body: &[u8]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend(hash(body).to_le_bytes());
    out.extend(body);
    out
}
pub fn with_new(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".new");
    name.into()
}
/// Written whole beside the old one before that is given up: whenever the power goes, one of the two is good.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let new = with_new(path);
    crate::platform::card(80.0, bytes.len());
    std::fs::write(&new, bytes)?;
    // The console does not rename over a file that is there.
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    std::fs::rename(&new, path)
}
fn read(path: &Path) -> Option<Vec<u8>> {
    [path.to_path_buf(), with_new(path)].iter().find_map(|p| {
        crate::platform::card(8.0, 0);
        let bytes = std::fs::read(p).ok()?;
        crate::platform::card(1.0, bytes.len());
        let body = bytes.strip_prefix(MAGIC)?;
        let (sum, body) = body.split_at_checked(8)?;
        (hash(body).to_le_bytes() == sum).then(|| body.to_vec())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_vita_core::format::{Section, State};
    fn header(names: &[&str]) -> Header {
        Header { sections: 2, size_x: 4, size_z: 4, states: names.iter().map(|n| State { name: (*n).into(), ..Default::default() }).collect(), ..Default::default() }
    }
    fn column() -> Column {
        let mut s = Section::new(3);
        (s.blocks[0], s.blocks[1], s.blocks[2]) = (1, 2, 3);
        Column { x: 1, z: 2, sections: vec![Some(s), None], tints: [[[9; 3]; 3]; 16], ..Default::default() }
    }
    fn open(root: &str, h: &Header) -> Store {
        Store::open(root, &Store::given(h), h, Arc::new(Blocks::new(&h.states))).unwrap()
    }
    /// The first four blocks of a column.
    fn first(s: &Store, x: i32, z: i32, h: &Header) -> Option<[u16; 4]> {
        s.load(x, z, h, &mut Tables::new()).map(|c| *c.0.sections[0].as_ref().unwrap().blocks.first_chunk().unwrap())
    }
    #[test]
    fn changes_wait_for_the_player_and_survive_new_block_numbers() {
        let root = std::env::temp_dir().join(format!("hvw-store-{}", std::process::id()));
        let root = root.to_str().unwrap();
        let old = header(&["air", "stone", "dirt", "sand"]);
        let store = open(root, &old);
        store.put(&column(), Kind::Mine);
        // They are there for whoever comes back, but a new start knows nothing of them.
        store.tidy(true).unwrap();
        assert_eq!((first(&store, 0, 0, &old), first(&store, 1, 2, &old)), (None, Some([1, 2, 3, 0])));
        assert_eq!(first(&open(root, &old), 1, 2, &old), None);
        store.save("game").unwrap();
        let next = open(root, &old);
        assert_eq!((first(&next, 1, 2, &old), next.load_game()), (Some([1, 2, 3, 0]), vec!["game".to_string()]));
        // The next version has no sand, and stone last.
        let new = header(&["air", "dirt", "glass", "stone"]);
        assert_eq!(first(&open(root, &new), 1, 2, &new), Some([3, 1, 0, 0]));
        // What a version before wrote to a file of its own counts until it is written anew.
        let single = |c: &Column| [store.table.to_le_bytes().to_vec(), format::encode_column(c)].concat();
        let mut c = Column { x: 2, z: 2, ..column() };
        write(&store.single((2, 2)), &sealed(&single(&c))).unwrap();
        std::fs::rename(store.single((2, 2)), with_new(&store.single((2, 2)))).unwrap();
        let next = open(root, &old);
        assert_eq!(first(&next, 2, 2, &old), Some([1, 2, 3, 0]));
        c.sections[0].as_mut().unwrap().blocks[0] = 3;
        next.put(&c, Kind::Mine);
        next.save("game").unwrap();
        assert_eq!(first(&open(root, &old), 2, 2, &old), Some([3, 2, 3, 0]));
        assert!(!with_new(&store.single((2, 2))).exists());
    }
    #[test]
    fn new_land_is_kept_through_a_lost_write_and_gives_way_to_changes() {
        let root = std::env::temp_dir().join(format!("hvw-land-{}", std::process::id()));
        let root = root.to_str().unwrap();
        let h = Header { seed: Some(9), ..header(&["air", "stone", "dirt", "sand"]) };
        let biomes = Some(format::Biomes { top: [1; 16], deep: vec![[2; 8]; 2] });
        let at = |x, z| Column { x, z, biomes: biomes.clone(), ..column() };
        let keep = |s: &Store, c: &Column| {
            s.put(c, Kind::Made);
            s.write_out(&mut s.card.lock().unwrap(), false).unwrap();
        };
        let store = open(root, &h);
        keep(&store, &at(-1, 20));
        keep(&store, &at(-3, 17));
        // The power goes in the middle of the third.
        let file = store.folder.join("l.-1.1");
        let whole = std::fs::metadata(&file).unwrap().len();
        keep(&store, &at(-4, 18));
        std::fs::OpenOptions::new().write(true).open(&file).unwrap().set_len(whole + 30).unwrap();
        let store = open(root, &h);
        let there = |s: &Store, x, z| first(s, x, z, &h).map(|b| b[1]);
        assert_eq!((there(&store, -1, 20), there(&store, -3, 17), there(&store, -4, 18)), (Some(2), Some(2), None));
        keep(&store, &at(-4, 18));
        let mut dug = at(-3, 17);
        dug.sections[0].as_mut().unwrap().blocks[1] = 0;
        store.put(&dug, Kind::Mine);
        store.save("").unwrap();
        let store = open(root, &h);
        assert_eq!((there(&store, -3, 17), there(&store, -4, 18)), (Some(0), Some(2)));
        // Land of before 0.7 does not say what lives there: it is made and kept anew.
        keep(&store, &Column { x: -5, z: 16, ..column() });
        assert_eq!(there(&store, -5, 16), None);
        keep(&store, &at(-5, 16));
        assert_eq!((there(&store, -5, 16), there(&open(root, &h), -5, 16)), (Some(2), Some(2)));
    }
    #[test]
    fn a_file_does_not_grow_with_every_save() {
        let root = std::env::temp_dir().join(format!("hvw-grow-{}", std::process::id()));
        let root = root.to_str().unwrap();
        let h = header(&["air", "stone", "dirt", "sand"]);
        let store = open(root, &h);
        // Blocks without order do not pack well.
        let noisy = |x: i32, n: u32| {
            let mut c = Column { x, ..column() };
            c.sections[0].as_mut().unwrap().blocks.iter_mut().enumerate().for_each(|(i, b)| *b = ((i as u32).wrapping_mul(2_654_435_761).wrapping_add(n) >> 13) as u16 & 3);
            c
        };
        store.put(&noisy(1, 0), Kind::Mine);
        for n in 0..600 {
            store.put(&noisy(0, n), Kind::Mine);
            store.save("").unwrap();
        }
        let size = std::fs::metadata(store.file((true, (0, 0)))).unwrap().len();
        assert!(size < 2 * WASTE + (64 << 10), "{size} bytes for two columns");
        let next = open(root, &h);
        for (x, n) in [(0, 599), (1, 0)] {
            assert_eq!(first(&next, x, 2, &h), noisy(x, n).sections[0].as_ref().unwrap().blocks.first_chunk().copied());
        }
    }
}
