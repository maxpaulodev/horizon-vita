//! What the player changed, kept beside the world it belongs to: a file for each changed column and one for the rest.
use horizon_vita_core::format::{self, Column, Header};
use horizon_vita_core::blocks::{Blocks, split};
use std::collections::HashMap;
use std::sync::Arc;
use std::io;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 4] = b"HVE1";

pub fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

pub struct Store {
    folder: PathBuf,
    /// Tells apart lists of block states: a new version of the world file may number its blocks anew.
    table: u64,
    blocks: Arc<Blocks>,
}

/// Old numbers to new ones, for a table other than this world's.
pub type Tables = HashMap<u64, Option<Vec<u16>>>;

impl Store {
    pub fn open(root: &str, h: &Header, blocks: Arc<Blocks>) -> io::Result<Self> {
        let mut place = Vec::new();
        for v in [h.min_section, h.sections as i32, h.min_x, h.min_z, h.size_x as i32, h.size_z as i32] {
            place.extend(v.to_le_bytes());
        }
        h.spawn.iter().for_each(|v| place.extend(v.to_bits().to_le_bytes()));
        let saves = Path::new(root).join("saves");
        let folder = saves.join(format!("{:016x}", hash(&place)));
        // One level at a time, whatever the system calls a folder that is there already.
        for f in [Path::new(root), &saves, &folder] {
            if let Err(e) = std::fs::create_dir(f)
                && !f.is_dir()
            {
                return Err(e);
            }
        }
        let list = h.states.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join("\n");
        let table = hash(list.as_bytes());
        let file = folder.join(format!("blocks-{table:016x}.txt"));
        if read(&file).is_none() {
            write(&file, &sealed(list.as_bytes()))?;
        }
        Ok(Self { folder, table, blocks })
    }
    fn column(&self, x: i32, z: i32) -> PathBuf {
        self.folder.join(format!("c.{x}.{z}"))
    }
    pub fn save(&self, c: &Column) -> io::Result<()> {
        let mut body = self.table.to_le_bytes().to_vec();
        body.extend(format::encode_column(c));
        write(&self.column(c.x, c.z), &sealed(&body))
    }
    /// The changed column, if it was changed.
    pub fn load(&self, x: i32, z: i32, h: &Header, tables: &mut Tables) -> Option<Column> {
        let body = read(&self.column(x, z))?;
        let (table, packed) = body.split_at_checked(8)?;
        let table = u64::from_le_bytes(table.try_into().ok()?);
        if table == self.table {
            return format::decode_column(packed, x, z, h.sections as usize, h.states.len()).ok();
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
        Some(c)
    }
    pub fn save_game(&self, text: &str) -> io::Result<()> {
        write(&self.folder.join("game.txt"), text.as_bytes())
    }
    pub fn load_game(&self) -> Vec<String> {
        ["game.txt", "game.txt.new"].iter().filter_map(|n| std::fs::read_to_string(self.folder.join(n)).ok()).collect()
    }
}

/// The bytes with their sum before them, so that a file cut short is known for one.
fn sealed(body: &[u8]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend(hash(body).to_le_bytes());
    out.extend(body);
    out
}
fn with_new(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".new");
    name.into()
}
/// Written whole beside the old one before that is given up: whenever the power goes, one of the two is good.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let new = with_new(path);
    std::fs::write(&new, bytes)?;
    // The console does not rename over a file that is there.
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    std::fs::rename(&new, path)
}
fn read(path: &Path) -> Option<Vec<u8>> {
    [path.to_path_buf(), with_new(path)].iter().find_map(|p| {
        let bytes = std::fs::read(p).ok()?;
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
        Header { sections: 2, size_x: 4, size_z: 4, states: names.iter().map(|n| State { name: n.to_string(), ..Default::default() }).collect(), ..Default::default() }
    }
    fn column() -> Column {
        let mut s = Section::new(3);
        (s.blocks[0], s.blocks[1], s.blocks[2]) = (1, 2, 3);
        Column { x: 1, z: 2, sections: vec![Some(s), None], tints: [[[9; 3]; 3]; 16] }
    }
    #[test]
    fn changes_survive_new_block_numbers_and_a_lost_write() {
        let root = std::env::temp_dir().join(format!("hvw-store-{}", std::process::id()));
        let root = root.to_str().unwrap();
        let old = header(&["air", "stone", "dirt", "sand"]);
        let blocks = |h: &Header| Arc::new(Blocks::new(&h.states));
        let store = Store::open(root, &old, blocks(&old)).unwrap();
        store.save(&column()).unwrap();
        let mut tables = Tables::new();
        assert!(store.load(0, 0, &old, &mut tables).is_none());
        assert_eq!(store.load(1, 2, &old, &mut tables).unwrap().sections[0].as_ref().unwrap().blocks[..4], [1, 2, 3, 0]);
        // The next version has no sand, and stone last.
        let new = header(&["air", "dirt", "glass", "stone"]);
        let next = Store::open(root, &new, blocks(&new)).unwrap();
        assert_eq!(next.load(1, 2, &new, &mut Tables::new()).unwrap().sections[0].as_ref().unwrap().blocks[..4], [3, 1, 0, 0]);
        // Power lost between taking away the old file and naming the new one.
        let path = store.column(1, 2);
        std::fs::rename(&path, with_new(&path)).unwrap();
        assert!(store.load(1, 2, &old, &mut tables).is_some());
        // And while writing: the new file is cut short, the old one still counts.
        store.save(&column()).unwrap();
        std::fs::write(with_new(&path), b"HVE1abc").unwrap();
        assert!(store.load(1, 2, &old, &mut tables).is_some());
    }
}
